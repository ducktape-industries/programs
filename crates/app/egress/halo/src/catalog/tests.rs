use super::*;
use abi::role::halo::CatalogEntry;

#[test]
fn a_page_carries_its_source_and_the_cursor_for_the_next_request() {
    let first = ask(b"{}").unwrap();
    assert_eq!(first.after, None);
    assert_eq!(u64::from(first.limit), store::LISTED);
    let page = CatalogPage {
        offered: vec![CatalogEntry {
            id: "town".into(),
            title: "Town".into(),
            summary: "Walk together".into(),
            needs: vec!["sessions".into()],
        }],
        next: Some("town".into()),
    };
    let answered = response(&[0xab], page);
    let body: serde_json::Value = serde_json::from_slice(&answered.body).unwrap();
    assert_eq!(body["halo"], "ab");
    assert_eq!(body["offered"][0]["needs"], json!(["sessions"]));
    let resume = json!({"after": body["next"], "limit": 1});
    let next = ask(resume.to_string().as_bytes()).unwrap();
    assert_eq!(next.after.as_deref(), Some("town"));
    assert_eq!(next.limit, 1);
    assert!(ask(br#"{"target":"/v1/catalog/put"}"#).is_err());
}
