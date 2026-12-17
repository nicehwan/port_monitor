use crate::model::*;
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub struct Store {
    directory: PathBuf,
}
impl Store {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }
    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> AppResult<T> {
        let path = self.directory.join(name);
        let mut bytes = Vec::new();
        match fs::File::open(path) {
            Ok(file) => {
                file.take(2 * 1024 * 1024 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(storage_error)?;
                if bytes.len() > 2 * 1024 * 1024 {
                    return Err(AppError::new(
                        "storage_failed",
                        "설정 파일이 허용 크기를 초과했습니다.",
                    ));
                }
                serde_json::from_slice(&bytes).map_err(|_| AppError::new("storage_corrupt", format!("{name} 파일을 읽을 수 없습니다. 기존 파일을 백업한 후 다시 저장해 주세요.")))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
            Err(e) => Err(storage_error(e)),
        }
    }
    fn write<T: Serialize>(&self, name: &str, value: &T) -> AppResult<()> {
        fs::create_dir_all(&self.directory).map_err(storage_error)?;
        atomic_write(
            &self.directory.join(name),
            &serde_json::to_vec_pretty(value).map_err(storage_error)?,
        )
    }
    pub fn settings(&self) -> AppResult<Settings> {
        let settings: Settings = self.read("settings.json")?;
        settings.validate()?;
        Ok(settings)
    }
    pub fn save_settings(&self, settings: &Settings) -> AppResult<()> {
        settings.validate()?;
        self.write("settings.json", settings)
    }
    pub fn activity(&self) -> AppResult<Vec<Activity>> {
        self.read("activity.json")
    }
    pub fn record(&self, activity: Activity) -> AppResult<()> {
        let mut entries = self.activity()?;
        entries.push(activity);
        if entries.len() > 1000 {
            entries.drain(..entries.len() - 1000);
        }
        self.write("activity.json", &entries)
    }
}
fn storage_error(error: impl std::fmt::Display) -> AppError {
    AppError::new(
        "storage_failed",
        format!("로컬 파일 저장/조회 실패: {error}"),
    )
}
fn atomic_write(path: &Path, data: &[u8]) -> AppResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| AppError::new("storage_failed", "설정 경로가 올바르지 않습니다."))?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(storage_error)?;
    file.write_all(data).map_err(storage_error)?;
    file.as_file().sync_all().map_err(storage_error)?;
    file.persist(path).map_err(storage_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_preferences_and_notes_across_restarts() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path().into());
        let mut settings = Settings {
            theme: "dark".into(),
            refresh_ms: 5000,
            ..Settings::default()
        };
        settings
            .notes
            .insert("tcp:3000:node".into(), "개인 프로젝트".into());
        store.save_settings(&settings).unwrap();
        let loaded = Store::new(directory.path().into()).settings().unwrap();
        assert_eq!(loaded.notes, settings.notes);
        assert_eq!(loaded.refresh_ms, 5000);
        settings.notes.insert("tcp:3000:node".into(), "수정".into());
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().notes["tcp:3000:node"], "수정");
    }
    #[test]
    fn corrupt_settings_are_reported_and_not_overwritten_on_read() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, "invalid").unwrap();
        assert_eq!(
            Store::new(directory.path().into())
                .settings()
                .unwrap_err()
                .code,
            "storage_corrupt"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), "invalid");
    }
}
