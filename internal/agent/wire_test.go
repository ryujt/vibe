//go:build !windows

package agent

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

// Uses the actual installed CLIs, a loopback model endpoint, dummy credentials,
// and a clean home. No production prompt, account, or remote model is required.
func TestInstalledCLITransport(t *testing.T) {
	if os.Getenv("VIBE_TEST_CLI_TRANSPORT") != "1" {
		t.Skip("opt in with VIBE_TEST_CLI_TRANSPORT=1")
	}
	for _, id := range []string{"claude", "gemini", "codex"} {
		t.Run(id, func(t *testing.T) {
			realCLI, err := exec.LookPath(id)
			if err != nil {
				t.Skip("CLI missing")
			}
			home := t.TempDir()
			const prompt = "Synthetic local transport marker 7824"
			request := make(chan string, 4)
			server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
				t.Log(r.Method, r.URL.Path)
				body, _ := io.ReadAll(io.LimitReader(r.Body, 4<<20))
				if strings.Contains(string(body), prompt) {
					select {
					case request <- string(body):
					default:
					}
				}
				if !strings.Contains(string(body), prompt) {
					http.Error(w, "unrelated call", 400)
					return
				}
				writeFixtureAnswer(w, id)
			}))
			defer server.Close()
			target := server.Listener.Addr().String()
			proxy := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
				if r.Method != "CONNECT" || r.Host != target {
					http.Error(w, "fixture denies remote traffic", 403)
					return
				}
				conn, err := net.Dial("tcp", target)
				if err != nil {
					http.Error(w, "dial failed", 502)
					return
				}
				client, _, err := w.(http.Hijacker).Hijack()
				if err != nil {
					conn.Close()
					return
				}
				defer client.Close()
				defer conn.Close()
				_, _ = io.WriteString(client, "HTTP/1.1 200 Connection established\r\n\r\n")
				go func() { _, _ = io.Copy(conn, client); _ = conn.Close() }()
				_, _ = io.Copy(client, conn)
			}))
			defer proxy.Close()
			// Do not propagate account/session overrides from the test runner.
			for _, e := range os.Environ() {
				name, _, _ := strings.Cut(e, "=")
				if name != "PATH" && name != "TMPDIR" && name != "SystemRoot" {
					t.Setenv(name, "")
				}
			}
			for name, val := range map[string]string{
				"HOME": home, "USERPROFILE": home, "GEMINI_CLI_HOME": home, "CODEX_HOME": filepath.Join(home, ".codex"),
				"ANTHROPIC_BASE_URL": server.URL, "GOOGLE_GEMINI_BASE_URL": server.URL, "OPENAI_BASE_URL": server.URL + "/v1",
				"ANTHROPIC_API_KEY": "offline-fixture", "GEMINI_API_KEY": "offline-fixture", "OPENAI_API_KEY": "offline-fixture",
				"HTTP_PROXY": proxy.URL, "HTTPS_PROXY": proxy.URL, "ALL_PROXY": proxy.URL, "NO_PROXY": "127.0.0.1,localhost",
				"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_TELEMETRY": "1",
			} {
				t.Setenv(name, val)
			}
			ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
			defer cancel()
			if id == "codex" {
				if err := os.MkdirAll(filepath.Join(home, ".codex"), 0700); err != nil {
					t.Fatal(err)
				}
				cmd := exec.CommandContext(ctx, id, "login", "--with-api-key")
				cmd.Stdin = strings.NewReader("offline-fixture")
				if b, err := cmd.CombinedOutput(); err != nil {
					t.Fatal(err, string(b))
				}
				// --ignore-user-config deliberately ignores personal providers.
				// Select the isolated loopback Responses endpoint for this test.
				bin := t.TempDir()
				t.Setenv("VIBE_FIXTURE_CODEX", realCLI)
				t.Setenv("VIBE_FIXTURE_URL", server.URL+"/v1")
				shim := `#!/bin/sh
exec "$VIBE_FIXTURE_CODEX" -c 'model_provider="fixture"' -c 'model="gpt-5.2"' -c 'model_providers.fixture.name="fixture"' -c "model_providers.fixture.base_url=\"$VIBE_FIXTURE_URL\"" -c 'model_providers.fixture.env_key="OPENAI_API_KEY"' -c 'model_providers.fixture.wire_api="responses"' "$@"
`
				if err := os.WriteFile(filepath.Join(bin, "codex"), []byte(shim), 0700); err != nil {
					t.Fatal(err)
				}
				t.Setenv("PATH", bin+string(os.PathListSeparator)+os.Getenv("PATH"))
			}
			r, err := New(t.TempDir())
			if err != nil {
				t.Fatal(err)
			}
			if _, err = r.configure(ctx, id, true); err != nil {
				t.Fatal(err)
			}
			answer, err := r.Ask(ctx, t.TempDir(), prompt)
			if err != nil || answer != "fixture reply" {
				t.Fatalf("fixture answer %q, %v", answer, err)
			}
			select {
			case body := <-request:
				if !strings.Contains(body, "name: project-guides") || !strings.Contains(body, "name: vibe-workflow") {
					t.Fatal("model request is missing bundled skills")
				}
				var obj map[string]json.RawMessage
				if err := json.Unmarshal([]byte(body), &obj); err != nil {
					t.Fatal(err)
				}
				var descriptions []struct {
					Name            string            `json:"name"`
					Type            string            `json:"type"`
					GeminiFunctions []json.RawMessage `json:"functionDeclarations"`
				}
				if len(obj["tools"]) > 0 {
					if err := json.Unmarshal(obj["tools"], &descriptions); err != nil {
						t.Fatal(err)
					}
				}
				for _, tool := range descriptions {
					if id == "gemini" && len(tool.GeminiFunctions) == 0 && tool.Name == "" && tool.Type == "" {
						continue
					}
					if id == "codex" && tool.Type == "function" && tool.Name == "request_user_input" {
						continue
					}
					t.Fatalf("CLI exposed unexpected tool %q (%s)", tool.Name, tool.Type)
				}
			default:
				t.Fatalf("local server never received the request: %v", err)
			}
		})
	}
}

func writeFixtureAnswer(w http.ResponseWriter, id string) {
	w.Header().Set("Content-Type", "text/event-stream")
	event := func(name, data string) { fmt.Fprintf(w, "event: %s\ndata: %s\n\n", name, data) }
	switch id {
	case "claude":
		event("message_start", `{"type":"message_start","message":{"id":"msg_fixture","type":"message","role":"assistant","model":"test","content":[],"stop_reason":null,"usage":{"input_tokens":1,"output_tokens":0}}}`)
		event("content_block_start", `{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}`)
		event("content_block_delta", `{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"fixture reply"}}`)
		event("content_block_stop", `{"type":"content_block_stop","index":0}`)
		event("message_delta", `{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}`)
		event("message_stop", `{"type":"message_stop"}`)
	case "gemini":
		fmt.Fprint(w, "data: "+`{"candidates":[{"index":0,"content":{"parts":[{"text":"fixture reply"}],"role":"model"},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":1,"candidatesTokenCount":2,"totalTokenCount":3}}`+"\n\n")
	case "codex":
		event("response.created", `{"type":"response.created","response":{"id":"resp_fixture"}}`)
		event("response.output_item.added", `{"type":"response.output_item.added","output_index":0,"item":{"type":"message","id":"msg_fixture","role":"assistant","content":[]}}`)
		event("response.output_text.delta", `{"type":"response.output_text.delta","item_id":"msg_fixture","output_index":0,"content_index":0,"delta":"fixture reply"}`)
		event("response.output_item.done", `{"type":"response.output_item.done","output_index":0,"item":{"type":"message","id":"msg_fixture","role":"assistant","content":[{"type":"output_text","text":"fixture reply"}]}}`)
		event("response.completed", `{"type":"response.completed","response":{"id":"resp_fixture","status":"completed","output":[],"usage":{"input_tokens":1,"output_tokens":2,"total_tokens":3}}}`)
	}
}
