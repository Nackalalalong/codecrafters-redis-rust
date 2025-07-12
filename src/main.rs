#![allow(unused_imports)]

use std::{collections::HashMap, fmt, fs::OpenOptions, io::Write, sync::Arc};

use anyhow::{anyhow, Result};
use bytes::BufMut;
use chrono::{DateTime, Duration, Utc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};

struct ExpirableData {
    data: DataType,
    inserted_at: DateTime<Utc>,
    lifetime_ms: Option<u32>,
}

type Store = Arc<Mutex<HashMap<String, ExpirableData>>>;

#[derive(Debug, Clone)]
enum DataType {
    List(Vec<DataType>),
    BulkString(String),
    NullBulkString,
    SimpleString(String),
}

impl DataType {
    pub fn to_resp_bytes(&self) -> Result<Vec<u8>> {
        let mut buffer = Vec::new();

        match self {
            DataType::List(_) => todo!(),
            DataType::BulkString(s) => {
                write!(&mut buffer, "${}\r\n{}\r\n", s.len(), s)?;
            }
            DataType::NullBulkString => write!(&mut buffer, "$-1\r\n")?,
            DataType::SimpleString(s) => {
                write!(&mut buffer, "+{}\r\n", s)?;
            }
        }

        Ok(buffer)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            DataType::BulkString(s) | DataType::SimpleString(s) => Some(s),
            _ => None,
        }
    }
}

#[derive(Debug)]
enum Prefix {
    List,
    BulkString,
}

impl Prefix {
    pub fn from_byte(b: u8) -> Result<Self> {
        match b {
            b'*' => Ok(Prefix::List),
            b'$' => Ok(Prefix::BulkString),
            _ => Err(anyhow!("Unknown prefix: {}", b)),
        }
    }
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
            let (_list_len, mut idx) = get_content_info(buf)?;

            while idx < buf.len() {
                let (item, consumed) = parse_bytes(&buf[idx..])?;
                datas.push(item);
                idx += consumed;
            }

            Ok((DataType::List(datas), idx))
        }

        Prefix::BulkString => {
            let (_len, content_start) = get_content_info(buf)?;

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
    let arg = get_argument(args, index)?;
    arg.as_str()
        .ok_or_else(|| anyhow!("can't convert arg to str"))
}

async fn handle_command(args: &[DataType], store: &Store) -> Result<DataType> {
    let command = args
        .get(0)
        .and_then(|d| d.as_str())
        .ok_or_else(|| anyhow!("Missing command"))?
        .to_lowercase();

    match command.as_str() {
        "echo" => Ok(get_argument(args, 1)?.clone()),
        "ping" => Ok(DataType::SimpleString("PONG".to_string())),
        "get" => {
            let map = store.lock().await;
            let arg_1_str = get_argument_str(args, 1)?;
            let value = map
                .get(arg_1_str)
                .map(|ed| {
                    // check expiration
                    if let Some(lifetime_ms) = ed.lifetime_ms {
                        // expired
                        if ed.inserted_at + Duration::milliseconds(lifetime_ms.into()) < Utc::now()
                        {
                            return None;
                        }
                    }
                    Some(ed.data.clone())
                })
                .flatten()
                .unwrap_or_else(|| DataType::NullBulkString);

            Ok(value)
        }
        "set" => {
            let mut map = store.lock().await;
            let key = get_argument_str(args, 1)?;
            let value = get_argument(args, 2)?;

            let lifetime_ms: Option<u32> = if args.len() >= 4 {
                if get_argument_str(args, 3)?.to_lowercase() == "px" {
                    Some(get_argument_str(args, 4)?.parse::<u32>()?)
                } else {
                    return Err(anyhow!("invalid argument after value to be set"));
                }
            } else {
                None
            };

            let expirable_data = ExpirableData {
                data: value.clone(),
                inserted_at: Utc::now(),
                lifetime_ms,
            };

            map.insert(key.to_owned(), expirable_data);

            Ok(DataType::SimpleString("OK".to_owned()))
        }
        _ => Err(anyhow!("Unknown command: {}", command)),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:6379").await?;
    println!("Listening on 127.0.0.1:6379");

    let store: Store = Arc::new(Mutex::new(HashMap::new()));

    loop {
        let (socket, _) = listener.accept().await?;
        let store_clone = Arc::clone(&store);
        tokio::spawn(async move {
            if let Err(e) = process(socket, store_clone).await {
                eprintln!("Connection error: {:?}", e);
            }
        });
    }
}

async fn process(mut stream: TcpStream, store: Store) -> Result<()> {
    let mut buf = [0; 512];

    loop {
        let read_bytes = stream.read(&mut buf).await?;
        if read_bytes == 0 {
            break;
        }

        let input = &buf[..read_bytes];
        println!("Received: {:?}", String::from_utf8_lossy(input));

        let (data, _) = parse_bytes(input)?;
        if let DataType::List(items) = data {
            let response = handle_command(&items, &store).await?;
            println!("Returning: {:?}", response);
            let bytes = response.to_resp_bytes()?;
            stream.write_all(&bytes).await?;
        }
    }

    Ok(())
}
