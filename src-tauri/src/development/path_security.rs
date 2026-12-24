//! Shared filesystem checks for controller-owned workspaces.
//! These checks detect redirects at inspection time. They are not an OS boundary
//! against a same-user process racing path replacement between system calls.
use std::{fs, io, path::Path};

pub(crate) fn is_redirect(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reject every reparse tag, not only symlinks and mount-point junctions.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

pub(super) fn reject_redirects(path: &Path) -> io::Result<()> {
    for ancestor in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) if is_redirect(&metadata) => {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "filesystem redirect rejected"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
