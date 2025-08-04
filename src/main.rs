mod command;
mod config;
mod spec;

use std::{cell::RefCell, rc::Rc};

use anyhow::Result;
use clap::Parser;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::{self, LocalSet},
};

use crate::{command::CommandHandler, config::Config, spec::store::Store};

pub type CommandHandlerRc = Rc<RefCell<CommandHandler>>;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let config = Config::parse();

    let listener = TcpListener::bind("127.0.0.1:6379").await?;
    println!("Listening on 127.0.0.1:6379");

    let store = Store::from_config(&config);

    let command_handler_rc = Rc::new(RefCell::new(CommandHandler::new(store, config)));

    let local = LocalSet::new();

    local.spawn_local(async move {
        loop {
            match listener.accept().await {
                Ok((socket, _)) => {
                    let handler_clone = command_handler_rc.clone();
                    task::spawn_local(async move {
                        if let Err(e) = process(socket, handler_clone).await {
                            eprintln!("Connection error: {:?}", e);
                        }
                    });
                }
                Err(e) => {
                    eprintln!("Listener error: {:?}", e);
                }
            }
        }
    });

    local.await;

    Ok(())
}

async fn process(mut stream: TcpStream, command_handler_rc: CommandHandlerRc) -> Result<()> {
    let mut buf = [0; 512];

    loop {
        let read_bytes = stream.read(&mut buf).await?;
        if read_bytes == 0 {
            break;
        }

        let input = &buf[..read_bytes];
        println!("Received: {:?}", String::from_utf8_lossy(input));

        let mut command_handler = command_handler_rc.borrow_mut();

        let response = command_handler.handle_input_bytes(input)?;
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
