//! Упаковка релизных артефактов (M5-4, D9–D10).
//!
//! Диспетчер платформенных скриптов `packaging/<os>/package.*`:
//! запускает сборку текущей ОС, печатает имена артефактов и их SHA256.
//! Новых зависимостей нет: SHA-256 считается здесь же.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Платформа упаковки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageOs {
    /// Windows: `.msi` + portable `.zip`.
    Windows,
    /// macOS: universal `.app` + `.dmg`.
    MacOs,
    /// Linux: `.AppImage` + `.deb`.
    Linux,
}

/// Платформа упаковки для текущей ОС.
pub fn current_os() -> Result<PackageOs, String> {
    os_from_name(std::env::consts::OS)
}

/// Преобразовать `std::env::consts::OS` в платформу упаковки.
fn os_from_name(name: &str) -> Result<PackageOs, String> {
    match name {
        "windows" => Ok(PackageOs::Windows),
        "macos" => Ok(PackageOs::MacOs),
        "linux" => Ok(PackageOs::Linux),
        other => Err(format!("неподдерживаемая ОС для упаковки: {other}")),
    }
}

/// Имена артефактов версии `version` для платформы `os` (D10).
pub fn artifact_names(version: &str, os: PackageOs) -> Vec<String> {
    match os {
        PackageOs::Windows => vec![
            format!("GladPlayer-{version}-x64.msi"),
            format!("GladPlayer-{version}-x64.zip"),
        ],
        PackageOs::MacOs => vec![
            format!("GladPlayer-{version}-universal.dmg"),
            "GladPlayer.app".to_owned(),
        ],
        PackageOs::Linux => vec![
            format!("GladPlayer-{version}-x86_64.AppImage"),
            format!("gladplayer_{version}_amd64.deb"),
        ],
    }
}

/// Строки `SHA256SUMS` в формате `sha256sum`: `<64 hex>  <имя>\n`.
pub fn sha256sums(entries: &[(String, PathBuf)]) -> Result<String, String> {
    let mut output = String::new();
    for (name, path) in entries {
        let data = std::fs::read(path)
            .map_err(|error| format!("не удалось прочитать {}: {error}", path.display()))?;
        let digest = sha256(&data);
        for byte in digest {
            let _ = write!(output, "{byte:02x}");
        }
        output.push_str("  ");
        output.push_str(name);
        output.push('\n');
    }
    Ok(output)
}

/// Записи для `SHA256SUMS`: только обычные файлы.
///
/// На macOS в перечень артефактов входит каталог `GladPlayer.app` — у него нет
/// хеша файла, поэтому в суммы попадает только `.dmg`.
pub fn file_entries(artifacts: &[PathBuf]) -> Vec<(String, PathBuf)> {
    artifacts
        .iter()
        .filter(|path| path.is_file())
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            Some((name, path.clone()))
        })
        .collect()
}

/// Путь к скрипту упаковки платформы.
fn script_path(root: &Path, os: PackageOs) -> PathBuf {
    match os {
        PackageOs::Windows => root.join("packaging").join("windows").join("package.ps1"),
        PackageOs::MacOs => root.join("packaging").join("macos").join("package.sh"),
        PackageOs::Linux => root.join("packaging").join("linux").join("package.sh"),
    }
}

/// Запустить упаковку платформы и вернуть пути собранных артефактов.
pub fn run(root: &Path, os: PackageOs, no_sign: bool) -> Result<Vec<PathBuf>, String> {
    let script = script_path(root, os);
    if !script.is_file() {
        return Err(format!("скрипт упаковки не найден: {}", script.display()));
    }
    let mut command = match os {
        PackageOs::Windows => {
            let mut command = Command::new("powershell.exe");
            command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
            command.arg(&script);
            if no_sign {
                command.arg("-NoSign");
            }
            command
        }
        PackageOs::MacOs | PackageOs::Linux => {
            let mut command = Command::new("bash");
            command.arg(&script);
            if no_sign {
                command.arg("--no-sign");
            }
            command
        }
    };
    command.current_dir(root);
    let status = command
        .status()
        .map_err(|error| format!("не удалось запустить {}: {error}", script.display()))?;
    if !status.success() {
        return Err(format!("скрипт упаковки завершился с ошибкой: {status}"));
    }

    let version = workspace_version(root)?;
    let out_dir = root.join("target").join("package");
    let expected: Vec<PathBuf> = artifact_names(&version, os)
        .into_iter()
        .map(|name| out_dir.join(name))
        .collect();
    let missing: Vec<String> = expected
        .iter()
        .filter(|path| !path.exists())
        .map(|path| path.display().to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "не найдены ожидаемые артефакты упаковки: {}",
            missing.join(", ")
        ));
    }
    Ok(expected)
}

/// Версия из секции `[workspace.package]` корневого `Cargo.toml`.
fn workspace_version(root: &Path) -> Result<String, String> {
    let manifest = root.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)
        .map_err(|error| format!("не удалось прочитать {}: {error}", manifest.display()))?;
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[workspace.package]";
            continue;
        }
        if !in_package {
            continue;
        }
        let Some(rest) = line.strip_prefix("version") else {
            continue;
        };
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if !value.is_empty() {
            return Ok(value.to_owned());
        }
    }
    Err("в Cargo.toml не найдена версия workspace".to_owned())
}

/// SHA-256 по FIPS 180-4 (без внешних зависимостей).
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut hash: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in message.as_chunks::<64>().0 {
        let mut words = [0_u32; 64];
        for (index, word) in words.iter_mut().take(16).enumerate() {
            let start = index * 4;
            *word = u32::from_be_bytes([
                chunk[start],
                chunk[start + 1],
                chunk[start + 2],
                chunk[start + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = words[index - 15].rotate_right(7)
                ^ words[index - 15].rotate_right(18)
                ^ (words[index - 15] >> 3);
            let s1 = words[index - 2].rotate_right(17)
                ^ words[index - 2].rotate_right(19)
                ^ (words[index - 2] >> 10);
            words[index] = words[index - 16]
                .wrapping_add(s0)
                .wrapping_add(words[index - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = hash;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(words[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        hash[0] = hash[0].wrapping_add(a);
        hash[1] = hash[1].wrapping_add(b);
        hash[2] = hash[2].wrapping_add(c);
        hash[3] = hash[3].wrapping_add(d);
        hash[4] = hash[4].wrapping_add(e);
        hash[5] = hash[5].wrapping_add(f);
        hash[6] = hash[6].wrapping_add(g);
        hash[7] = hash[7].wrapping_add(h);
    }

    let mut output = [0_u8; 32];
    for (index, word) in hash.iter().enumerate() {
        output[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Уникальный временный каталог теста.
    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gladplayer-package-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("временный каталог");
        dir
    }

    #[test]
    fn artifact_names_windows() {
        let names = artifact_names("0.1.0", PackageOs::Windows);

        assert!(names.contains(&"GladPlayer-0.1.0-x64.msi".to_owned()));
        assert!(names.contains(&"GladPlayer-0.1.0-x64.zip".to_owned()));
    }

    #[test]
    fn artifact_names_macos() {
        let names = artifact_names("0.1.0", PackageOs::MacOs);

        assert!(names.contains(&"GladPlayer-0.1.0-universal.dmg".to_owned()));
        assert!(names.contains(&"GladPlayer.app".to_owned()));
    }

    #[test]
    fn artifact_names_linux() {
        let names = artifact_names("0.1.0", PackageOs::Linux);

        assert!(names.contains(&"GladPlayer-0.1.0-x86_64.AppImage".to_owned()));
        assert!(names.contains(&"gladplayer_0.1.0_amd64.deb".to_owned()));
    }

    #[test]
    fn sha256sums_format() {
        let dir = temp_dir("sums");
        let file = dir.join("abc.txt");
        std::fs::write(&file, b"abc").expect("файл записан");

        let text = sha256sums(&[("abc.txt".to_owned(), file)]).expect("суммы посчитаны");

        assert_eq!(
            text,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  abc.txt\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_entries_skip_directories() {
        let dir = temp_dir("entries");
        let file = dir.join("GladPlayer-0.1.0-x64.msi");
        std::fs::write(&file, b"data").expect("файл записан");
        let app = dir.join("GladPlayer.app");
        std::fs::create_dir_all(&app).expect("каталог создан");

        let entries = file_entries(&[app, file]);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "GladPlayer-0.1.0-x64.msi");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_os_error() {
        let error = os_from_name("plan9").expect_err("неизвестная ОС — ошибка");

        assert!(error.contains("неподдерживаемая ОС"));
    }

    #[test]
    fn run_missing_script() {
        let dir = temp_dir("missing");
        let error = run(&dir, PackageOs::Linux, true).expect_err("скрипта нет — ошибка");

        assert!(error.contains("не найден"), "ошибка: {error}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
