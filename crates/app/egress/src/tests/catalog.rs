use super::*;

#[test]
fn a_catalog_endpoint_elects_the_assigned_placement_without_http() {
    let chain = chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let assign = Op::Assign {
        service: SERVICE.into(),
        nodes: vec![ADA.to_vec()],
    };
    submit(&chain, OWNER, &assign).unwrap();
    let wasm = b"\0asm".to_vec();
    let code = blob_id(HashKind::Sha256, "program", &wasm).unwrap();
    chain.host(PROGRAM).borrow_mut().blobs.insert(
        code,
        Blob {
            kind: "program".into(),
            body: wasm,
        },
    );
    let endpoint = |base: &str| Op::Endpoint {
        service: SERVICE.into(),
        endpoint: Some(Endpoint {
            code,
            needs: vec![Capability::Submit],
            base: Some(base.into()),
        }),
    };
    for other in ["catalog:/put", "health:/query"] {
        let refused = submit(&chain, OWNER, &endpoint(other)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    submit(&chain, OWNER, &endpoint(crate::HEALTH_BASE)).unwrap();
    submit(&chain, OWNER, &endpoint(CATALOG_BASE)).unwrap();
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Submit]);
    ask(&chain, http_request(SERVICE, "/", Vec::new()));
    assert_eq!(request_row(&chain, 1).unwrap().node, ADA);
}
