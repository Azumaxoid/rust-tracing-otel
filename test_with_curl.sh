#!/bin/bash
# curlを使ったAPIテストスクリプト
# サーバーが起動していることを前提とします

set -e

BASE_URL="http://localhost:3000"
COLORS=true

# 色の定義
if [ "$COLORS" = true ]; then
    GREEN='\033[0;32m'
    BLUE='\033[0;34m'
    YELLOW='\033[1;33m'
    RED='\033[0;31m'
    NC='\033[0m' # No Color
else
    GREEN=''
    BLUE=''
    YELLOW=''
    RED=''
    NC=''
fi

# テスト結果カウンター
TOTAL_TESTS=0
PASSED_TESTS=0
FAILED_TESTS=0

# テスト実行関数
run_test() {
    local test_name="$1"
    local method="$2"
    local endpoint="$3"
    local data="$4"
    local expected_status="$5"
    
    TOTAL_TESTS=$((TOTAL_TESTS + 1))
    
    echo -e "${BLUE}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
    echo -e "${YELLOW}テスト #${TOTAL_TESTS}: ${test_name}${NC}"
    echo -e "${BLUE}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
    
    # curlコマンドを構築
    if [ -z "$data" ]; then
        echo -e "リクエスト: ${method} ${endpoint}"
        response=$(curl -s -w "\n%{http_code}" -X "${method}" "${BASE_URL}${endpoint}")
    else
        echo -e "リクエスト: ${method} ${endpoint}"
        echo -e "データ: ${data}"
        response=$(curl -s -w "\n%{http_code}" -X "${method}" "${BASE_URL}${endpoint}" \
            -H "Content-Type: application/json" \
            -d "${data}")
    fi
    
    # レスポンスとステータスコードを分離
    status_code=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d')
    
    echo -e "ステータスコード: ${status_code}"
    echo -e "レスポンス:"
    echo "$body" | jq '.' 2>/dev/null || echo "$body"
    
    # ステータスコードを検証
    if [ "$status_code" = "$expected_status" ]; then
        echo -e "${GREEN}✅ 成功: ステータスコードが期待値 ${expected_status} と一致${NC}"
        PASSED_TESTS=$((PASSED_TESTS + 1))
    else
        echo -e "${RED}❌ 失敗: 期待値 ${expected_status}、実際 ${status_code}${NC}"
        FAILED_TESTS=$((FAILED_TESTS + 1))
    fi
    
    echo ""
    sleep 0.5  # サーバーへの負荷を軽減
}

# メイン処理
echo -e "${GREEN}╔════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║   🧪 Axum Server API テストスイート           ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════╝${NC}"
echo ""

# サーバーの起動確認
echo -e "${BLUE}📡 サーバーの接続確認中...${NC}"
if ! curl -s -f "${BASE_URL}/health" > /dev/null; then
    echo -e "${RED}❌ エラー: サーバーが起動していません${NC}"
    echo -e "${YELLOW}以下のコマンドでサーバーを起動してください:${NC}"
    echo -e "  ./run_with_newrelic.sh axum_server"
    exit 1
fi
echo -e "${GREEN}✅ サーバーが起動しています${NC}"
echo ""

# テストケース実行
run_test "ヘルスチェック" "GET" "/health" "" "200"
run_test "ルートエンドポイント" "GET" "/" "" "200"
run_test "ユーザー取得 (ID: 123)" "GET" "/users/123" "" "200"
run_test "ユーザー取得 (ID: 456)" "GET" "/users/456" "" "200"
run_test "ユーザー作成 (Alice)" "POST" "/users" '{"name":"Alice","email":"alice@example.com"}' "200"
run_test "ユーザー作成 (Bob)" "POST" "/users" '{"name":"Bob","email":"bob@example.com"}' "200"
run_test "ユーザー作成 (Charlie)" "POST" "/users" '{"name":"Charlie","email":"charlie@example.com"}' "200"
run_test "存在しないエンドポイント" "GET" "/nonexistent" "" "404"

# 結果サマリー
echo -e "${GREEN}╔════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║   📊 テスト結果サマリー                       ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════╝${NC}"
echo ""
echo -e "合計テスト数: ${TOTAL_TESTS}"
echo -e "${GREEN}成功: ${PASSED_TESTS}${NC}"
if [ $FAILED_TESTS -gt 0 ]; then
    echo -e "${RED}失敗: ${FAILED_TESTS}${NC}"
else
    echo -e "失敗: ${FAILED_TESTS}"
fi
echo ""

# 終了コード
if [ $FAILED_TESTS -gt 0 ]; then
    echo -e "${RED}❌ テストに失敗しました${NC}"
    exit 1
else
    echo -e "${GREEN}✅ すべてのテストが成功しました！${NC}"
    exit 0
fi
