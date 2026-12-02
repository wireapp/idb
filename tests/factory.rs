use std::future::IntoFuture;

use idb::{request::OpenDatabaseRequest, Factory};
use wasm_bindgen::{closure::Closure, JsCast};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn test_factory_new() {
    let factory = Factory::new();
    assert!(
        factory.is_ok(),
        "Factory::new() should be Ok(): {}",
        factory.unwrap_err()
    );
}

#[wasm_bindgen_test]
async fn test_factory_open_delete() {
    let factory = Factory::new().unwrap();

    let open_request = factory.open("test", None);
    assert!(
        open_request.is_ok(),
        "Factory::open() should be Ok(): {}",
        open_request.unwrap_err()
    );

    let database = open_request.unwrap().await;
    assert!(
        database.is_ok(),
        "OpenRequest::into_future() should be Ok(): {}",
        database.unwrap_err()
    );
    let database = database.unwrap();

    database.close();

    let delete = factory.delete("test").unwrap().await;
    assert!(
        delete.is_ok(),
        "Factory::delete() should be Ok(): {}",
        delete.unwrap_err()
    );
}

async fn assert_dropped_open_request_is_cleaned_up(name: &str, drop_future: bool) {
    let factory = Factory::new().unwrap();
    factory.delete(name).unwrap().await.unwrap();

    let raw: web_sys::IdbOpenDbRequest = factory.open(name, None).unwrap().into();
    let request: OpenDatabaseRequest = raw.clone().into();
    let (closed_sender, closed_receiver) = tokio::sync::oneshot::channel();
    let raw_for_cleanup = raw.clone();
    let cleanup = Closure::once(move || {
        let database: web_sys::IdbDatabase = raw_for_cleanup.result().unwrap().unchecked_into();
        database.close();
        closed_sender.send(()).unwrap();
    });
    // Dropping a Rust request does not cancel the browser's open operation. Use
    // a separate listener so converting to a future cannot replace the cleanup.
    raw.add_event_listener_with_callback("success", cleanup.as_ref().unchecked_ref())
        .unwrap();

    if drop_future {
        drop(request.into_future());
    } else {
        drop(request);
    }

    closed_receiver.await.unwrap();
    raw.remove_event_listener_with_callback("success", cleanup.as_ref().unchecked_ref())
        .unwrap();
    drop(cleanup);
    factory.delete(name).unwrap().await.unwrap();
}

#[wasm_bindgen_test]
async fn test_factory_open_request_drop() {
    assert_dropped_open_request_is_cleaned_up("factory_open_request_drop", false).await;
}

#[wasm_bindgen_test]
async fn test_factory_open_request_future_drop() {
    assert_dropped_open_request_is_cleaned_up("factory_open_request_future_drop", true).await;
}
