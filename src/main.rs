mod command;
mod spec;

use std::{collections::HashMap, sync::Arc};

use anyhow::Result;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};

use crate::{command::CommandHandler, spec::Store};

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
    let command_handler = CommandHandler::new(store);

    loop {
        let read_bytes = stream.read(&mut buf).await?;
        if read_bytes == 0 {
            break;
        }

        let input = &buf[..read_bytes];
        println!("Received: {:?}", String::from_utf8_lossy(input));

        let response = command_handler.handle_input_bytes(input).await?;
        if let Some(content) = response {
            println!("Returning: {:?}", content);
            let bytes = content.to_resp_bytes()?;
            stream.write_all(&bytes).await?;
        } else {
            println!("No response content.");
        }
    }

    Ok(())
}
