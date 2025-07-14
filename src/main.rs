mod command;
mod config;
mod spec;

use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};

use crate::{command::CommandHandler, config::Config, spec::store::{Store, StoreLock}};

#[tokio::main]
async fn main() -> Result<()> {
    let config_lock = Arc::new(Config::parse());

    let listener = TcpListener::bind("127.0.0.1:6379").await?;
    println!("Listening on 127.0.0.1:6379");

    let store_lock= Arc::new(Mutex::new(Store::from_config(&config_lock)));

    loop {
        let (socket, _) = listener.accept().await?;
        let store_lock_clone = Arc::clone(&store_lock);
        let config_lock_clone = Arc::clone(&config_lock);
        tokio::spawn(async move {
            if let Err(e) = process(socket, store_lock_clone, config_lock_clone).await {
                eprintln!("Connection error: {:?}", e);
            }
        });
    }
}

async fn process(mut stream: TcpStream, store_lock: StoreLock, config_lock: Arc<Config>) -> Result<()> {
    let mut buf = [0; 512];
    let command_handler = CommandHandler::new(store_lock, config_lock);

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
