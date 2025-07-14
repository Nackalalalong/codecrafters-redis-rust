use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Utc};

use crate::{
    config::Config, spec::{datatype::{DataType, Prefix}, store::StoreLock},
};

pub struct CommandHandler {
    store_lock: StoreLock,
    config: Arc<Config>,
}

impl CommandHandler {
    pub fn new(store_lock: StoreLock, config: Arc<Config>) -> Self {
        CommandHandler { store_lock, config }
    }

    fn get_content_info(buf: &[u8]) -> Result<(usize, usize)> {
        let len_start = 1;
        let mut len_end = len_start;

        while len_end < buf.len() && buf[len_end].is_ascii_digit() {
            len_end += 1;
        }

        let len_str = std::str::from_utf8(&buf[len_start..len_end])?;
        let len = len_str.parse::<usize>()?;
        let content_start = len_end + 2; // Skip \r\n

        Ok((len, content_start))
    }

    fn parse_bytes(buf: &[u8]) -> Result<(DataType, usize)> {
        let prefix = Prefix::from_byte(buf[0])?;

        match prefix {
            Prefix::List => {
                let mut datas = Vec::new();
                let (_list_len, mut idx) = Self::get_content_info(buf)?;

                while idx < buf.len() {
                    let (item, consumed) = Self::parse_bytes(&buf[idx..])?;
                    datas.push(item);
                    idx += consumed;
                }

                Ok((DataType::List(datas), idx))
            }

            Prefix::BulkString => {
                let (_len, content_start) = Self::get_content_info(buf)?;

                let mut end = content_start;
                while end + 1 < buf.len() {
                    if buf[end] == b'\r' && buf[end + 1] == b'\n' {
                        break;
                    }
                    end += 1;
                }

                let content = std::str::from_utf8(&buf[content_start..end])?.to_string();
                Ok((DataType::BulkString(content), end + 2))
            }
        }
    }

    fn get_argument<'a>(args: &'a [DataType], index: usize) -> Result<&'a DataType> {
        args.get(index)
            .ok_or_else(|| anyhow!("Missing argument at index {}", index))
    }

    fn get_argument_str(args: &[DataType], index: usize) -> Result<&str> {
        let arg = Self::get_argument(args, index)?;
        arg.as_str()
            .ok_or_else(|| anyhow!("can't convert arg to str"))
    }

    async fn handle_command(&self, args: &[DataType]) -> Result<DataType> {
        let command = args
            .get(0)
            .and_then(|d| d.as_str())
            .ok_or_else(|| anyhow!("Missing command"))?
            .to_lowercase();

        match command.as_str() {
            "echo" => Ok(Self::get_argument(args, 1)?.clone()),
            "ping" => Ok(DataType::SimpleString("PONG".to_string())),
            "get" => {
                let store_guard = self.store_lock.lock().await;
                let arg_1_str = Self::get_argument_str(args, 1)?;

                Ok(store_guard.get(arg_1_str))
            }
            "config" => {
                let arg_1_str = Self::get_argument_str(args, 1)?;
                match arg_1_str.to_lowercase().as_str() {
                    "get" => {
                        let arg_2_str = Self::get_argument_str(args, 2)?;
                        let field_value = self
                            .config
                            .get_field_value(arg_2_str)
                            .ok_or_else(|| anyhow!("invalid config field: {}", arg_2_str))?;

                        Ok(DataType::List(vec![
                            DataType::BulkString(arg_2_str.to_owned()),
                            DataType::BulkString(field_value.to_string()),
                        ]))
                    }
                    other => Err(anyhow!("unsupported config subcommand: {}", other)),
                }
            }
            "set" => {
                let key = Self::get_argument_str(args, 1)?;
                let value = Self::get_argument(args, 2)?;

                let expiration: Option<DateTime<Utc>> = if args.len() >= 4 {
                    if Self::get_argument_str(args, 3)?.to_lowercase() == "px" {
                        let lifetime_ms = Self::get_argument_str(args, 4)?.parse::<u32>()?;
                        Some(Utc::now() + Duration::milliseconds(lifetime_ms.into()))
                    } else {
                        return Err(anyhow!("invalid argument after value to be set"));
                    }
                } else {
                    None
                };

                let mut store_guard = self.store_lock.lock().await;
                store_guard.set(key, value.clone(), expiration);

                Ok(DataType::SimpleString("OK".to_owned()))
            }
            _ => Err(anyhow!("Unknown command: {}", command)),
        }
    }

    pub async fn handle_input_bytes(&self, input: &[u8]) -> Result<Option<DataType>> {
        let (data, _) = Self::parse_bytes(input)?;
        if let DataType::List(items) = data {
            let response = self.handle_command(&items).await?;

            return Ok(Some(response));
        }

        Ok(None)
    }
}
