use anyhow::Result;
use clap::Parser;
use std::{
    borrow::Cow, env, path::{Path, PathBuf}
};

#[derive(Parser, Debug)]
pub struct Config {
    #[arg(long, value_parser = absolute_path, default_value = "/tmp/redis-data")]
    pub dir: PathBuf,

    #[arg(long, value_parser = absolute_path, default_value = "dump.rdb")]
    pub dbfilename: PathBuf,
}


impl Config {
    pub fn get_field_value(&self, field: &str) -> Option<Cow<'_, str>> {
        match field {
            "dir" => Some(self.dir.to_string_lossy()),
            "dbfilename" => Some(self.dbfilename.to_string_lossy()),
            _ => None,
        }
    }
}


fn absolute_path(s: &str) -> Result<PathBuf> {
    let path = Path::new(s);
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir().map(|cwd| cwd.join(path))?)
    }
}
