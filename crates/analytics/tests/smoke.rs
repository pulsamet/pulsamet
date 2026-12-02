#[tokio::test]
async fn clickhouse_answers() {
    let client = pulsamet_analytics::client("http://127.0.0.1:8123", "pulsamet", "password", "pulsamet");
    let one: u8 = client.query("SELECT 1").fetch_one().await.unwrap();
    assert_eq!(one, 1);
}
