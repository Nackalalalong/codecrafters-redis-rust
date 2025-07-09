#![allow(unused_imports)]
use bytes::BufMut;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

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

        stream.write(b"+PONG\r\n").await.unwrap();
    }
}
