#![allow(unused_imports)]
use std::{fmt, io::Write};

use anyhow::{anyhow, Result};
use bytes::BufMut;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

enum DataType {
    List(Vec<DataType>),
    BulkString(String),
}

impl DataType {
    pub fn to_resp_bytes(&self) -> Result<Vec<u8>> {
        match self {
            DataType::List(data_types) => todo!(),
            DataType::BulkString(s) => {
                let mut buffer: Vec<u8> = Vec::new();
                write!(&mut buffer, "${}\r\n{}\r\n", s.len(), s)?;

                Ok(buffer)
            }
        }
    }
}

enum Prefix {
    List,
    BulkString,
}

impl Prefix {
    pub fn from_byte(b: u8) -> Result<Self> {
        match b {
            b'*' => Ok(Prefix::List),
            b'$' => Ok(Prefix::BulkString),
            _ => Err(anyhow!("unknown prefix")),
        }
    }
}

fn get_content_info(buf: &[u8]) -> Result<(usize, usize)> {
    let len_start_index = 1;
    let mut len_end_index = 1;

    for (i, b) in buf.iter().enumerate() {
        // prefix
        if i == 0 {
            continue;
        }
        if b.is_ascii_digit() {
            len_end_index = i;
        } else {
            break;
        }
    }

    let len: usize = String::from_utf8(buf[len_start_index..=len_end_index].to_vec())?.parse()?;
    let content_start_index = len_end_index + 3; // skip \r\n

    Ok((len, content_start_index))
}

fn parse_bytes(buf: &[u8]) -> Result<(DataType, usize)> {
    let prefix = Prefix::from_byte(buf[0])?;
    match prefix {
        Prefix::List => {
            let mut datas = Vec::new();
            let (_content_length, content_start_index) = get_content_info(buf)?;
            // prefix for first content
            let mut prefix_index = content_start_index;

            loop {
                let (data, next_prefix_index) = parse_bytes(&buf[prefix_index..])?;
                datas.push(data);

                prefix_index = next_prefix_index;
                if prefix_index >= buf.len() {
                    break;
                }
            }

            Ok((DataType::List(datas), prefix_index))
        }
        Prefix::BulkString => {
            let (_content_length, content_start_index) = get_content_info(buf)?;
            let mut content_end_index = content_start_index;
            for (i, b) in buf[content_start_index..].iter().enumerate() {
                if *b == b'\n' && buf[i - 1] == b'\r' {
                    content_end_index = i - 2; // inclusive
                    break;
                }
            }

            let text = String::from_utf8(buf[content_start_index..=content_end_index].to_vec())?;
            let next_prefix_index = content_end_index + 3;

            Ok((DataType::BulkString(text), next_prefix_index))
        }
    }
}

#[tokio::main]
async fn main() {
    // You can use print statements as follows for debugging, they'll be visible when running tests.
    println!("Logs from your program will appear here!");

    // Uncomment this block to pass the first stage

    let listener = TcpListener::bind("127.0.0.1:6379").await.unwrap();

    loop {
        // The second item contains the IP and port of the new connection.
        let (socket, _) = listener.accept().await.unwrap();
        tokio::spawn(async move {
            process(socket).await;
        });
    }
}

async fn process(mut stream: TcpStream) {
    println!("accepted new connection");
    let mut buf = [0; 512];
    // stream.read(&mut buf).unwrap();

    loop {
        let read_count = stream.read(&mut buf).await.unwrap();
        if read_count == 0 {
            break;
        }
        let (data, _) = parse_bytes(&buf).unwrap();
        match data {
            DataType::List(datas) => {
                let argument = &datas[1];
                stream
                    .write(&argument.to_resp_bytes().unwrap())
                    .await
                    .unwrap();
            }
            DataType::BulkString(_) => todo!(),
        }
    }
}
