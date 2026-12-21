//! `RemoteFs` over one SFTP session.

use super::*;

#[async_trait]
impl RemoteFs for SftpFs {
    async fn canonicalize(&self, path: &str) -> KResult<String> {
        let resolved = self.sftp.canonicalize(path).await.map_err(error)?;
        Ok(resolved.to_string_lossy().into_owned())
    }

    async fn home_dir(&self) -> KResult<String> {
        self.canonicalize(".").await
    }

    async fn list(&self, path: &str) -> KResult<Vec<FileEntry>> {
        let listing = self.sftp.read_dir(path).await.map_err(error)?;
        Ok(listing
            .map(|item| {
                let name = item.file_name();
                entry(&join(path, &name.to_string_lossy()), &item.metadata())
            })
            .collect())
    }

    async fn stat(&self, path: &str) -> KResult<FileEntry> {
        let attrs = self.sftp.symlink_metadata(path).await.map_err(error)?;
        Ok(entry(path, &attrs))
    }

    async fn read_range(&self, path: &str, offset: u64, len: u64) -> KResult<Bytes> {
        let mut file = self.sftp.open(path).await.map_err(error)?;
        file.seek(SeekFrom::Start(offset)).await?;
        let mut data = Vec::new();
        file.take(len).read_to_end(&mut data).await?;
        Ok(Bytes::from(data))
    }

    async fn write_file(
        &self,
        path: &str,
        data: Bytes,
        mode: Option<u32>,
        expect_sha256: Option<String>,
    ) -> KResult<()> {
        if let Some(expected) = expect_sha256 {
            let current = self.sftp.read(path).await.map_err(error)?;
            if !hex::encode(Sha256::digest(&current)).eq_ignore_ascii_case(&expected) {
                return Err(KError::Conflict(format!(
                    "{path} changed since it was read"
                )));
            }
        }
        let temporary = format!("{path}.moorline-tmp-{}", std::process::id());
        let mut file = self.sftp.create(&temporary).await.map_err(error)?;
        file.write_all(&data).await?;
        file.shutdown().await?;
        if let Some(mode) = mode {
            self.chmod(&temporary, mode).await?;
        }
        let renamed = self
            .sftp
            .posix_rename(&temporary, path)
            .await
            .map_err(error)?;
        if renamed {
            Ok(())
        } else {
            self.sftp.rename(&temporary, path).await.map_err(error)
        }
    }

    async fn mkdir(&self, path: &str, recursive: bool) -> KResult<()> {
        if !recursive {
            return self.sftp.create_dir(path).await.map_err(error);
        }
        let mut current = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            current = format!("{current}/{part}");
            if self.sftp.try_exists(&current).await.map_err(error)? {
                continue;
            }
            self.sftp.create_dir(&current).await.map_err(error)?;
        }
        Ok(())
    }

    async fn remove(&self, path: &str, recursive: bool) -> KResult<()> {
        if recursive {
            return self.remove_tree(path).await;
        }
        let attrs = self.sftp.symlink_metadata(path).await.map_err(error)?;
        if attrs.file_type().is_dir() {
            self.sftp.remove_dir(path).await.map_err(error)
        } else {
            self.sftp.remove_file(path).await.map_err(error)
        }
    }

    async fn rename(&self, from: &str, to: &str) -> KResult<()> {
        self.sftp.rename(from, to).await.map_err(error)
    }

    async fn chmod(&self, path: &str, mode: u32) -> KResult<()> {
        let attrs = FileAttributes {
            permissions: Some(mode),
            ..FileAttributes::empty()
        };
        self.sftp.set_metadata(path, attrs).await.map_err(error)
    }

    async fn symlink(&self, _target: &str, _link: &str) -> KResult<()> {
        Err(KError::Unsupported("symlinks in the e2e harness".into()))
    }
}
