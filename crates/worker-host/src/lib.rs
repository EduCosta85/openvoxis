use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ready {
    version: u32,
    kind: String,
    seq: u32,
}
#[derive(Default)]
pub struct Handshake(bool);
impl Handshake {
    pub fn accept(&mut self, line: &str) -> bool {
        if self.0 {
            return false;
        }
        let Ok(event) = serde_json::from_str::<Ready>(line) else {
            return false;
        };
        self.0 = event.version == 1 && event.kind == "ready" && event.seq == 0;
        self.0
    }
}
#[test]
fn validates_wire_examples_and_rejects_duplicates() {
    let mut host = Handshake::default();
    assert!(!host.accept(include_str!("../../../tests/fixtures/incompatible.json")));
    let msg = include_str!("../../../tests/fixtures/ready.json");
    assert!(host.accept(msg));
    assert!(!host.accept(msg));
}
