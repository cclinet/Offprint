use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use offprint_backend::db::init_db;
use offprint_backend::{build_app, AppState};
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

async fn setup_test_app() -> (axum::Router, TempDir) {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join(".offprint").join("offprint.db");
    let pool = init_db(&db_path).await.unwrap();
    let state = AppState {
        pool,
        library_dir: dir.path().to_path_buf(),
    };
    (build_app(state, None), dir)
}

async fn json_request(
    app: &axum::Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    let req_body = if let Some(v) = body {
        builder = builder.header("content-type", "application/json");
        Body::from(v.to_string())
    } else {
        Body::empty()
    };

    let resp = app.clone().oneshot(builder.body(req_body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()))
    };
    (status, val)
}

#[tokio::test]
async fn test_full_vault_lifecycle() {
    let (app, dir) = setup_test_app().await;

    // 1. Health check
    let (status, body) = json_request(&app, Method::GET, "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");

    // 2. Create multi-level folders (ML -> Transformers)
    let (status, ml) = json_request(
        &app,
        Method::POST,
        "/api/folders",
        Some(json!({ "name": "ML" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let ml_id = ml["id"].as_str().unwrap().to_string();
    assert!(dir.path().join("ML").is_dir());

    let (status, tf) = json_request(
        &app,
        Method::POST,
        "/api/folders",
        Some(json!({ "name": "Transformers", "parent_id": ml_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let tf_id = tf["id"].as_str().unwrap().to_string();
    assert_eq!(tf["rel_path"], "ML/Transformers");
    assert!(dir.path().join("ML/Transformers").is_dir());

    // 3. Place two minimal valid PDFs on disk and test vault sync
    let minimal_pdf = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n";
    tokio::fs::write(dir.path().join("ML/Transformers/attention.pdf"), minimal_pdf)
        .await
        .unwrap();
    tokio::fs::write(dir.path().join("ML/bert.pdf"), minimal_pdf)
        .await
        .unwrap();

    let (status, sync) = json_request(&app, Method::POST, "/api/vault/sync", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sync["papers_added"], 2);

    // 4. List papers recursively under ML
    let (status, papers) = json_request(
        &app,
        Method::GET,
        &format!("/api/papers?folder_id={ml_id}&recursive=true"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = papers.as_array().unwrap();
    assert_eq!(arr.len(), 2);

    let p1 = arr
        .iter()
        .find(|p| p["file_stem"] == "attention")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let p2 = arr
        .iter()
        .find(|p| p["file_stem"] == "bert")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // 5. Save Markdown note next to PDF
    let (status, note) = json_request(
        &app,
        Method::PUT,
        &format!("/api/papers/{p1}/note"),
        Some(json!({ "content": "# Attention Notes\nSee [p.3](#page=3)" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(note["exists"], true);
    assert!(dir.path().join("ML/Transformers/attention.md").is_file());

    // 6. Rename folder ML -> AI and verify disk + DB paths rebased
    let (status, renamed) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/folders/{ml_id}"),
        Some(json!({ "name": "AI" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["rel_path"], "AI");
    assert!(dir.path().join("AI/Transformers/attention.pdf").is_file());
    assert!(dir.path().join("AI/Transformers/attention.md").is_file());

    let (status, p1_detail) =
        json_request(&app, Method::GET, &format!("/api/papers/{p1}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(p1_detail["pdf_rel_path"], "AI/Transformers/attention.pdf");
    assert_eq!(p1_detail["note_rel_path"], "AI/Transformers/attention.md");

    // 7. Tags CRUD & assignment
    let (status, tag) = json_request(
        &app,
        Method::POST,
        "/api/tags",
        Some(json!({ "name": "NLP", "color": "#10b981" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let tag_id = tag["id"].as_str().unwrap().to_string();

    let (status, assigned) = json_request(
        &app,
        Method::PUT,
        &format!("/api/papers/{p1}/tags"),
        Some(json!({ "tag_ids": [tag_id] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(assigned.as_array().unwrap().len(), 1);

    // 8. Links & Graph
    let (status, self_link) = json_request(
        &app,
        Method::POST,
        "/api/links",
        Some(json!({ "source_paper_id": p1, "target_paper_id": p1 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let _ = self_link;

    let (status, link) = json_request(
        &app,
        Method::POST,
        "/api/links",
        Some(json!({
            "source_paper_id": p2,
            "target_paper_id": p1,
            "relation_type": "extends",
            "note": "BERT builds on Transformer encoder"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(link["relation_type"], "extends");
    let link_id = link["id"].as_str().unwrap().to_string();

    // Update link relation_type, note, bidirectional, and swap direction
    let (status, updated_link) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/links/{link_id}"),
        Some(json!({
            "source_paper_id": p1,
            "target_paper_id": p2,
            "relation_type": "inspires",
            "note": "Transformer inspired BERT",
            "bidirectional": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_link["relation_type"], "inspires");
    assert_eq!(updated_link["note"], "Transformer inspired BERT");
    assert_eq!(updated_link["bidirectional"], true);
    assert_eq!(updated_link["source_paper_id"], p1);
    assert_eq!(updated_link["target_paper_id"], p2);

    let (status, graph) = json_request(&app, Method::GET, "/api/graph", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(graph["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(graph["edges"].as_array().unwrap().len(), 1);

    // 9. Move paper p1 to root and verify both .pdf and .md moved
    let (status, moved_p1) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/papers/{p1}"),
        Some(json!({ "folder_id": null, "last_read_page": 5 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(moved_p1["pdf_rel_path"], "attention.pdf");
    assert_eq!(moved_p1["last_read_page"], 5);
    assert!(dir.path().join("attention.pdf").is_file());
    assert!(dir.path().join("attention.md").is_file());

    // 10. Serve PDF endpoint returns application/pdf
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(&format!("/api/papers/{p1}/pdf"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-type").unwrap(),
        "application/pdf"
    );

    // 11. Delete non-empty folder without force returns 409
    let (status, _) =
        json_request(&app, Method::DELETE, &format!("/api/folders/{ml_id}"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // 12. Upload a local PDF via multipart/form-data
    let boundary = "----OffprintTestBoundary";
    let mut payload = Vec::new();
    payload.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"folder_id\"\r\n\r\n{tf_id}\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nUploaded SSRN Paper\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"ssrn-4095405.pdf\"\r\nContent-Type: application/pdf\r\n\r\n"
        )
        .as_bytes(),
    );
    payload.extend_from_slice(minimal_pdf);
    payload.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let upload_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/papers/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(upload_resp.status(), StatusCode::CREATED);
    let upload_bytes = upload_resp.into_body().collect().await.unwrap().to_bytes();
    let uploaded: Value = serde_json::from_slice(&upload_bytes).unwrap();
    assert_eq!(uploaded["title"], "Uploaded SSRN Paper");
    assert_eq!(
        uploaded["pdf_rel_path"],
        "AI/Transformers/Uploaded-SSRN-Paper.pdf"
    );
    assert!(dir
        .path()
        .join("AI/Transformers/Uploaded-SSRN-Paper.pdf")
        .is_file());

    // 13. Reorder papers and verify persisted sort order
    let uploaded_id = uploaded["id"].as_str().unwrap().to_string();
    let (status, _) = json_request(
        &app,
        Method::PUT,
        "/api/papers/reorder",
        Some(json!({ "paper_ids": [p1, uploaded_id, p2] })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, ordered_list) = json_request(&app, Method::GET, "/api/papers", None).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = ordered_list
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![p1.as_str(), uploaded_id.as_str(), p2.as_str()]);
}
