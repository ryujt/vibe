//! Lets a headless service live only as long as a browser workspace is open.
use axum::response::{
    sse::{Event, KeepAlive, Sse},
    IntoResponse, Response,
};
use std::{
    convert::Infallible,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Time to open the first page, including a slow manual paste of the address.
const FIRST_PAGE: Duration = Duration::from_secs(5 * 60);
/// A reload, a tab handover or a dropped connection reconnects within this time.
const RECONNECT: Duration = Duration::from_secs(10);

struct State {
    open: usize,
    until: Instant,
}
pub struct Presence(Mutex<State>);

struct Page(Arc<Presence>);
impl Drop for Page {
    fn drop(&mut self) {
        let mut state = self.0 .0.lock().unwrap();
        state.open -= 1;
        state.until = state.until.max(Instant::now() + RECONNECT);
    }
}

impl Presence {
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(State {
            open: 0,
            until: Instant::now() + FIRST_PAGE,
        })))
    }
    /// Keep the service available while a newly issued address is being opened.
    pub fn extend(&self, time: Duration) {
        let mut state = self.0.lock().unwrap();
        state.until = state.until.max(Instant::now() + time);
    }
    /// Hold one connection for an open page. Dropping the response body releases it.
    pub fn stream(self: &Arc<Self>) -> Response {
        let page = {
            let mut state = self.0.lock().unwrap();
            state.open += 1;
            state.until = Instant::now();
            Page(self.clone())
        };
        let stream = async_stream::stream! {
            let _page = page;
            yield Ok::<Event, Infallible>(Event::default().comment("open"));
            std::future::pending::<()>().await;
        };
        Sse::new(stream)
            .keep_alive(KeepAlive::new().interval(Duration::from_secs(5)))
            .into_response()
    }
    pub async fn closed(&self) {
        loop {
            {
                let state = self.0.lock().unwrap();
                if state.open == 0 && Instant::now() >= state.until {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
}
