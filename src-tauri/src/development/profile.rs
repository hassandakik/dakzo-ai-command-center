use super::intelligence::RepositoryKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum VerificationProfile {
    Node,
    TypeScript,
    ReactVite,
    Cargo,
    Tauri,
    /// Only for the commands of a technology adapter, never for the engine.
    Python,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProfileDescriptor {
    pub profile: VerificationProfile,
    pub image_reference: &'static str,
    pub commands: Vec<Vec<&'static str>>,
    pub unavailable_code: Option<&'static str>,
    pub memory_limit_bytes: u64,
    pub pids_limit: u64,
    pub tmpfs_limit_bytes: u64,
    pub image_profile: &'static str,
    pub linux_platform_notice: Option<&'static str>,
}

pub(crate) fn profile_for_kind(kind: RepositoryKind) -> ProfileDescriptor {
    match kind{
        RepositoryKind::JavaScript=>ProfileDescriptor{profile:VerificationProfile::Node,image_reference:"docker.io/library/node:24-bookworm-slim",commands:vec![vec!["node","--test"]],unavailable_code:None,memory_limit_bytes:268_435_456,pids_limit:64,tmpfs_limit_bytes:67_108_864,image_profile:"node-24.23.0",linux_platform_notice:None},
        RepositoryKind::TypeScript=>ProfileDescriptor{profile:VerificationProfile::TypeScript,image_reference:"localhost/dakzo/typescript-vite-build:1",commands:vec![vec!["npm","ci","--offline","--ignore-scripts"],vec!["npm","run","build","--offline"],vec!["npm","test","--offline"]],unavailable_code:None,memory_limit_bytes:1_073_741_824,pids_limit:128,tmpfs_limit_bytes:536_870_912,image_profile:"typescript-vite-v1",linux_platform_notice:None},
        RepositoryKind::ReactVite=>ProfileDescriptor{profile:VerificationProfile::ReactVite,image_reference:"localhost/dakzo/typescript-vite-build:1",commands:vec![vec!["npm","ci","--offline","--ignore-scripts"],vec!["npm","run","build","--offline"],vec!["npm","test","--offline"]],unavailable_code:None,memory_limit_bytes:1_073_741_824,pids_limit:128,tmpfs_limit_bytes:536_870_912,image_profile:"typescript-vite-v1",linux_platform_notice:None},
        RepositoryKind::RustCargo=>ProfileDescriptor{profile:VerificationProfile::Cargo,image_reference:"localhost/dakzo/rust-build:1",commands:vec![vec!["cargo","test","--locked","--offline","--no-run","--message-format=json"],vec!["cargo","test","--locked","--offline","--","--test-threads=1"]],unavailable_code:None,memory_limit_bytes:8_589_934_592,pids_limit:256,tmpfs_limit_bytes:6_442_450_944,image_profile:"rust-v1",linux_platform_notice:None},
        RepositoryKind::Tauri=>ProfileDescriptor{profile:VerificationProfile::Tauri,image_reference:"localhost/dakzo/tauri-build:1",commands:vec![vec!["npm","ci","--offline","--ignore-scripts"],vec!["npm","run","build","--offline"],vec!["npm","test","--offline"],vec!["cargo","test","--locked","--offline","--no-run","--message-format=json","--manifest-path","src-tauri/Cargo.toml"],vec!["cargo","test","--locked","--offline","--manifest-path","src-tauri/Cargo.toml","--","--test-threads=1"]],unavailable_code:None,memory_limit_bytes:12_884_901_888,pids_limit:384,tmpfs_limit_bytes:8_589_934_592,image_profile:"tauri-v1",linux_platform_notice:Some("Linux compilation and tests do not verify Windows-specific Rust/Tauri code paths or Windows runtime behavior.")},
        RepositoryKind::Unknown=>ProfileDescriptor{profile:VerificationProfile::Unsupported,image_reference:"",commands:Vec::new(),unavailable_code:Some("NO_AUTHORIZED_ISOLATION"),memory_limit_bytes:0,pids_limit:0,tmpfs_limit_bytes:0,image_profile:"",linux_platform_notice:None},
    }
}

pub(crate) fn descriptor(profile: VerificationProfile) -> ProfileDescriptor {
    match profile {
        VerificationProfile::Node => profile_for_kind(RepositoryKind::JavaScript),
        VerificationProfile::TypeScript => profile_for_kind(RepositoryKind::TypeScript),
        VerificationProfile::ReactVite => profile_for_kind(RepositoryKind::ReactVite),
        VerificationProfile::Cargo => profile_for_kind(RepositoryKind::RustCargo),
        VerificationProfile::Tauri => profile_for_kind(RepositoryKind::Tauri),
        // No kind of repository leads here: the engine writes no Python by itself.
        VerificationProfile::Python => ProfileDescriptor {
            profile,
            image_reference: "localhost/dakzo/python-build:1",
            commands: vec![vec!["python", "-m", "pytest"]],
            unavailable_code: None,
            memory_limit_bytes: 1_073_741_824,
            pids_limit: 128,
            tmpfs_limit_bytes: 536_870_912,
            image_profile: "python-v1",
            linux_platform_notice: None,
        },
        VerificationProfile::Unsupported => profile_for_kind(RepositoryKind::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::{profile_for_kind, VerificationProfile};
    use crate::development::intelligence::RepositoryKind;

    #[test]
    fn python_is_only_for_adapter_commands() {
        let python = super::descriptor(VerificationProfile::Python);
        assert_eq!((python.image_reference, python.image_profile, python.pids_limit), ("localhost/dakzo/python-build:1", "python-v1", 128));
        for kind in [RepositoryKind::JavaScript, RepositoryKind::TypeScript, RepositoryKind::ReactVite, RepositoryKind::RustCargo, RepositoryKind::Tauri, RepositoryKind::Unknown] {
            assert_ne!(profile_for_kind(kind).profile, VerificationProfile::Python);
        }
    }

    #[test]
    fn profiles_use_only_fixed_offline_commands_and_exact_local_images() {
        let node = profile_for_kind(RepositoryKind::JavaScript);
        assert_eq!(node.profile, VerificationProfile::Node);
        assert_eq!(
            node.image_reference,
            "docker.io/library/node:24-bookworm-slim"
        );
        assert_eq!(node.commands, vec![vec!["node", "--test"]]);

        let typescript = profile_for_kind(RepositoryKind::TypeScript);
        assert_eq!(typescript.profile, VerificationProfile::TypeScript);
        assert_eq!(
            typescript.image_reference,
            "localhost/dakzo/typescript-vite-build:1"
        );
        assert_eq!(
            typescript.commands,
            vec![
                vec!["npm", "ci", "--offline", "--ignore-scripts"],
                vec!["npm", "run", "build", "--offline"],
                vec!["npm", "test", "--offline"]
            ]
        );
        assert_eq!(typescript.memory_limit_bytes, 1_073_741_824);
        assert_eq!(typescript.pids_limit, 128);

        let cargo = profile_for_kind(RepositoryKind::RustCargo);
        assert_eq!(cargo.profile, VerificationProfile::Cargo);
        assert_eq!(cargo.image_reference, "localhost/dakzo/rust-build:1");
        assert_eq!(
            cargo.commands,
            vec![
                vec![
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "--no-run",
                    "--message-format=json"
                ],
                vec![
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "--",
                    "--test-threads=1"
                ]
            ]
        );
        assert_eq!(cargo.memory_limit_bytes, 8_589_934_592);
        assert_eq!(cargo.pids_limit, 256);
        assert_eq!(cargo.tmpfs_limit_bytes, 6_442_450_944);

        let tauri = profile_for_kind(RepositoryKind::Tauri);
        assert_eq!(tauri.profile, VerificationProfile::Tauri);
        assert_eq!(tauri.image_reference, "localhost/dakzo/tauri-build:1");
        assert_eq!(
            tauri.commands,
            vec![
                vec!["npm", "ci", "--offline", "--ignore-scripts"],
                vec!["npm", "run", "build", "--offline"],
                vec!["npm", "test", "--offline"],
                vec![
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "--no-run",
                    "--message-format=json",
                    "--manifest-path",
                    "src-tauri/Cargo.toml"
                ],
                vec![
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "--manifest-path",
                    "src-tauri/Cargo.toml",
                    "--",
                    "--test-threads=1"
                ]
            ]
        );
        assert_eq!(tauri.memory_limit_bytes, 12_884_901_888);
        assert_eq!(tauri.pids_limit, 384);
        assert_eq!(tauri.tmpfs_limit_bytes, 8_589_934_592);
        assert!(tauri
            .linux_platform_notice
            .is_some_and(|notice| notice.contains("Windows-specific")));
        for descriptor in [node, typescript, cargo, tauri] {
            assert!(descriptor
                .commands
                .iter()
                .flatten()
                .all(|argument| !argument.contains("http")
                    && !matches!(*argument, "sh" | "bash" | "cmd" | "powershell")));
        }
    }

    #[test]
    fn unsupported_repository_profile_fails_closed() {
        let unknown = profile_for_kind(RepositoryKind::Unknown);
        assert_eq!(unknown.profile, VerificationProfile::Unsupported);
        assert!(unknown.commands.is_empty());
        assert_eq!(unknown.unavailable_code, Some("NO_AUTHORIZED_ISOLATION"));
    }
}
