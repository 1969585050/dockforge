use std::collections::HashMap;
use std::sync::Mutex;

use dockforge_core::{DockForgeError, Result, SecretStore};
use keyring::Entry;

pub const SECRET_SERVICE_NAME: &str = "dev.dockforge.git-sync";

#[derive(Default)]
pub struct OsKeyringSecretStore;

impl SecretStore for OsKeyringSecretStore {
    fn set_secret(&self, service: &str, account: &str, value: &str) -> Result<()> {
        let entry = Entry::new(service, account)
            .map_err(|e| DockForgeError::SecretStore(format!("创建凭据项失败: {e}")))?;
        entry
            .set_password(value)
            .map_err(|e| DockForgeError::SecretStore(format!("保存凭据失败: {e}")))?;
        Ok(())
    }

    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>> {
        let entry = Entry::new(service, account)
            .map_err(|e| DockForgeError::SecretStore(format!("读取凭据项失败: {e}")))?;
        match entry.get_password() {
            Ok(pwd) => Ok(Some(pwd)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(DockForgeError::SecretStore(format!("获取凭据失败: {e}"))),
        }
    }

    fn delete_secret(&self, service: &str, account: &str) -> Result<()> {
        let entry = Entry::new(service, account)
            .map_err(|e| DockForgeError::SecretStore(format!("定位凭据项失败: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(DockForgeError::SecretStore(format!("删除凭据失败: {e}"))),
        }
    }
}

#[derive(Default)]
pub struct InMemorySecretStore {
    data: Mutex<HashMap<(String, String), String>>,
}

impl SecretStore for InMemorySecretStore {
    fn set_secret(&self, service: &str, account: &str, value: &str) -> Result<()> {
        let mut map = self
            .data
            .lock()
            .map_err(|_| DockForgeError::SecretStore("锁失败".to_string()))?;
        map.insert(
            (service.to_string(), account.to_string()),
            value.to_string(),
        );
        Ok(())
    }

    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>> {
        let map = self
            .data
            .lock()
            .map_err(|_| DockForgeError::SecretStore("锁失败".to_string()))?;
        Ok(map
            .get(&(service.to_string(), account.to_string()))
            .cloned())
    }

    fn delete_secret(&self, service: &str, account: &str) -> Result<()> {
        let mut map = self
            .data
            .lock()
            .map_err(|_| DockForgeError::SecretStore("锁失败".to_string()))?;
        map.remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}
