#![allow(unused_imports)]

use std::{fmt, fs::OpenOptions, io::Write};

use anyhow::{anyhow, Result};
use bytes::BufMut;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

#[derive(Debug, Clone)]
enum DataType {
    List(Vec<DataType>),
    BulkString(String),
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

fn handle_command(args: &[DataType]) -> Result<DataType> {
    let command = args
        .get(0)
        .and_then(|d| d.as_str())
        .ok_or_else(|| anyhow!("Missing command"))?
        .to_lowercase();

    match command.as_str() {
        "echo" => Ok(args.get(1).cloned().ok_or_else(|| anyhow!("Missing argument"))?),
        "ping" => Ok(DataType::SimpleString("PONG".to_string())),
        _ => Err(anyhow!("Unknown command: {}", command)),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:6379").await?;
    println!("Listening on 127.0.0.1:6379");

    loop {
        let (socket, _) = listener.accept().await?;
        tokio::spawn(async move {
            if let Err(e) = process(socket).await {
                eprintln!("Connection error: {:?}", e);
            }
        });
    }
}

async fn process(mut stream: TcpStream) -> Result<()> {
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
            let response = handle_command(&items)?;
            let bytes = response.to_resp_bytes()?;
            stream.write_all(&bytes).await?;
        }
    }

    Ok(())
}
