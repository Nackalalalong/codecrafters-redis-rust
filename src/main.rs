#![allow(unused_imports)]
use std::{io::{Read, Write}, net::TcpListener};

use bytes::BufMut;

fn main() {
    // You can use print statements as follows for debugging, they'll be visible when running tests.
    println!("Logs from your program will appear here!");

    // Uncomment this block to pass the first stage
    
    let listener = TcpListener::bind("127.0.0.1:6379").unwrap();
    
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                println!("accepted new connection");
                let mut buf: Vec<u8> = Vec::new();
                stream.read(&mut buf).unwrap();

                // let mut out_buf: Vec<u8> = Vec::new();
                String::from_utf8(buf).unwrap().matches("PING").for_each(|_|{
                    // out_buf.extend_from_slice(b"+PONG\r\n");
                    stream.write_all(b"+PONG\r\n").unwrap();
                });
                
            }
            Err(e) => {
                println!("error: {}", e);
            }
        }
    }
}
