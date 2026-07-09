use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub alias: String,
    pub source: String,
    pub score: f64,
    pub last_accessed: u64,
}

pub struct Database {
    db: sled::Db,
    aliases: sled::Tree,
    by_path: sled::Tree,
}

impl Database {
    pub fn open() -> Result<Self, Box<dyn std::error::Error>> {
        let config_dir = dirs::config_dir()
            .ok_or("cannot find config directory")?
            .join("neshane");
        std::fs::create_dir_all(&config_dir)?;
        let db = sled::open(config_dir.join("db"))?;
        let aliases = db.open_tree("aliases")?;
        let by_path = db.open_tree("by_path")?;
        Ok(Self { db, aliases, by_path })
    }

    pub fn insert_entry(&self, entry: &Entry) -> Result<(), Box<dyn std::error::Error>> {
        let value = serde_json::to_vec(entry)?;
        self.aliases.insert(entry.alias.as_bytes(), value)?;
        self.by_path.insert(entry.path.as_bytes(), entry.alias.as_bytes())?;
        Ok(())
    }

    pub fn get_by_alias(&self, alias: &str) -> Result<Option<Entry>, Box<dyn std::error::Error>> {
        if let Some(data) = self.aliases.get(alias.as_bytes())? {
            Ok(Some(serde_json::from_slice(&data)?))
        } else {
            Ok(None)
        }
    }

    #[allow(dead_code)]
    pub fn get_by_path(&self, path: &str) -> Result<Option<Entry>, Box<dyn std::error::Error>> {
        if let Some(data) = self.by_path.get(path.as_bytes())? {
            let alias = String::from_utf8(data.to_vec())?;
            self.get_by_alias(&alias)
        } else {
            Ok(None)
        }
    }

    pub fn all_entries(&self) -> Result<Vec<Entry>, Box<dyn std::error::Error>> {
        let mut entries = vec![];
        for result in self.aliases.iter() {
            let (_, value) = result?;
            entries.push(serde_json::from_slice(&value)?);
        }
        Ok(entries)
    }

    pub fn remove_by_alias(&self, alias: &str) -> Result<Option<Entry>, Box<dyn std::error::Error>> {
        if let Some(data) = self.aliases.remove(alias.as_bytes())? {
            let entry: Entry = serde_json::from_slice(&data)?;
            self.by_path.remove(entry.path.as_bytes())?;
            Ok(Some(entry))
        } else {
            Ok(None)
        }
    }

    pub fn clear(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.aliases.clear()?;
        self.by_path.clear()?;
        Ok(())
    }

    pub fn flush(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.db.flush()?;
        Ok(())
    }
}
