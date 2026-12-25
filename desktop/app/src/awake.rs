//! Keeps the screen from turning off while someone reads. Desktops of all
//! kinds listen to the same request, which ends with the app at the latest.

use gpui::App;

pub struct Awake {
    asks: async_channel::Sender<bool>,
    is_on: bool,
}

impl Awake {
    pub fn new(cx: &App) -> Self {
        let (asks, wanted) = async_channel::unbounded();
        cx.background_executor().spawn(keep(wanted)).detach();
        Self { asks, is_on: false }
    }

    pub fn set(&mut self, on: bool) {
        if std::mem::replace(&mut self.is_on, on) != on {
            _ = self.asks.try_send(on);
        }
    }
}

#[cfg(target_os = "linux")]
async fn keep(wanted: async_channel::Receiver<bool>) {
    const NAME: &str = "org.freedesktop.ScreenSaver";
    let mut kept: Option<(zbus::Connection, u32)> = None;
    while let Ok(on) = wanted.recv().await {
        if let Some((bus, cookie)) = kept.take() {
            _ = bus.call_method(Some(NAME), "/org/freedesktop/ScreenSaver", Some(NAME), "UnInhibit", &cookie).await;
        }
        if on {
            // Where nobody listens, the screen just turns off as always.
            let ask = async {
                let bus = zbus::Connection::session().await?;
                let reply = bus.call_method(Some(NAME), "/org/freedesktop/ScreenSaver", Some(NAME), "Inhibit", &(crate::settings::NAME, "Reading")).await?;
                let cookie: u32 = reply.body().deserialize()?;
                zbus::Result::Ok((bus, cookie))
            };
            kept = ask.await.ok();
        }
    }
}

#[cfg(not(target_os = "linux"))]
async fn keep(wanted: async_channel::Receiver<bool>) {
    while wanted.recv().await.is_ok() {}
}
