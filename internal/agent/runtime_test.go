//go:build !windows

package agent

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func cli(t *testing.T, dir, id, body string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(dir, id), []byte("#!/bin/sh\n"+body), 0700); err != nil {
		t.Fatal(err)
	}
}

func api(t *testing.T, mux *http.ServeMux, method, path, payload string, code int) []byte {
	t.Helper()
	w := httptest.NewRecorder()
	mux.ServeHTTP(w, httptest.NewRequest(method, path, strings.NewReader(payload)))
	if w.Code != code {
		t.Fatalf("%s %s: %d %s", method, path, w.Code, w.Body)
	}
	return w.Body.Bytes()
}

func TestRuntimeAdaptersAndRecovery(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("PATH", dir)
	t.Setenv("GEMINI_CLI_HOME", t.TempDir())
	t.Setenv("GEMINI_API_KEY", "test-value")
	t.Setenv("VIBE_CAPTURE", filepath.Join(dir, "captured"))
	help := "--safe-mode --tools --strict-mcp-config --no-session-persistence --ignore-user-config --ephemeral --sandbox --json --disable --admin-policy --approval-mode --allowed-mcp-server-names --output-format"
	for _, p := range profiles {
		providerOutput := map[string]string{"codex": "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"codex reply\"}}\n{\"type\":\"turn.completed\"}", "claude": "{\"result\":\"claude reply\",\"is_error\":false}", "gemini": "{\"response\":\"gemini reply\"}"}[p.id]
		cli(t, dir, p.id, `case "$*" in
*--help*) echo '`+help+`';exit;;
*"features list") exit 0;;
"login status") exit 0;;
"auth status --json") echo '{"loggedIn":true}';exit;;
esac
printf '%s\n' "$@" > "$VIBE_CAPTURE.args"
pwd > "$VIBE_CAPTURE.cwd"
/bin/cat > "$VIBE_CAPTURE"
printf '%s\n' '`+providerOutput+`'`)
	}
	data := t.TempDir()
	r, err := New(data)
	if err != nil {
		t.Fatal(err)
	}
	mux := http.NewServeMux()
	r.Register(mux)
	var rows []Agent
	if err := json.Unmarshal(api(t, mux, "GET", "/api/agents", "", 200), &rows); err != nil {
		t.Fatal(err)
	}
	if len(rows) != 3 {
		t.Fatal(rows)
	}
	for _, a := range rows {
		if !a.Installed || a.Ready || a.Status != "needs_skills" {
			t.Fatal(a)
		}
		body := `{"agent":"` + a.ID + `"}`
		api(t, mux, "POST", "/api/agents/select", body, 409)
		api(t, mux, "POST", "/api/skills", body, 200)
		out, err := r.Ask(context.Background(), dir, "test-only prompt")
		if err != nil || out != a.ID+" reply" {
			t.Fatalf("%s %q %v", a.ID, out, err)
		}
		content, err := os.ReadFile(os.Getenv("VIBE_CAPTURE"))
		if err != nil {
			t.Fatal(err)
		}
		for _, s := range catalog {
			if !strings.Contains(string(content), "name: "+s.ID) {
				t.Fatal(s.ID)
			}
		}
		if !strings.Contains(string(content), "test-only prompt") {
			t.Fatal("prompt missing")
		}
		flags, _ := os.ReadFile(os.Getenv("VIBE_CAPTURE") + ".args")
		restriction := map[string]string{"claude": "--tools\n\n", "codex": "--sandbox\nread-only\n", "gemini": "--admin-policy\n"}
		if !strings.Contains(string(flags), restriction[a.ID]) {
			t.Fatal(string(flags))
		}
		cwd, _ := os.ReadFile(os.Getenv("VIBE_CAPTURE") + ".cwd")
		if strings.TrimSpace(string(cwd)) == dir {
			t.Fatal("project exposed")
		}
	}
	r, err = New(data)
	if err != nil {
		t.Fatal(err)
	}
	if r.state.Selected != "gemini" {
		t.Fatal(r.state.Selected)
	}
	mux = http.NewServeMux()
	r.Register(mux)
	api(t, mux, "POST", "/api/agents/select", `{"agent":"codex"}`, 200)
	name := r.state.Bundles["codex"]
	api(t, mux, "POST", "/api/skills", `{"agent":"codex"}`, 200)
	if r.state.Bundles["codex"] != name {
		t.Fatal("healthy install replaced")
	}
	if err := os.WriteFile(filepath.Join(r.base, name, "project-guides", "guides", "method-R.md"), []byte("corrupted"), 0600); err != nil {
		t.Fatal(err)
	}
	if _, err := r.Ask(context.Background(), dir, "unusable"); err == nil {
		t.Fatal("used corrupt skills")
	}
	api(t, mux, "POST", "/api/agents/select", `{"agent":"codex"}`, 409)
	api(t, mux, "POST", "/api/skills", `{"agent":"codex"}`, 200)
	if _, err := r.Ask(context.Background(), dir, "test-only"); err != nil {
		t.Fatal(err)
	}
}

func TestProcessCancellationAndLimits(t *testing.T) {
	dir := t.TempDir()
	marker := filepath.Join(dir, "child-ran")
	cli(t, dir, "waiter", `(/bin/sleep 0.4; echo alive > "$1") & wait`)
	ctx, cancel := context.WithTimeout(context.Background(), 100*time.Millisecond)
	defer cancel()
	if _, err := invoke(ctx, filepath.Join(dir, "waiter"), dir, "", nil, []string{marker}); !errors.Is(err, context.DeadlineExceeded) {
		t.Fatal(err)
	}
	time.Sleep(450 * time.Millisecond)
	if _, err := os.Stat(marker); !errors.Is(err, os.ErrNotExist) {
		t.Fatal("child survived cancellation")
	}
	var b limitedBuffer
	b.max = 2
	n, err := b.Write([]byte("123"))
	if err != nil || n != 3 || b.data.String() != "12" || !b.overflow {
		t.Fatal(b.data.String(), n, err)
	}
}

func TestProbeAndProviderFailure(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("PATH", dir)
	if got := probe(context.Background(), profiles[0], dir); got.Status != "missing" {
		t.Fatal(got)
	}
	cli(t, dir, "claude", "echo old")
	if got := probe(context.Background(), profiles[0], dir); got.Status != "incompatible" {
		t.Fatal(got)
	}
	cli(t, dir, "claude", `case "$1" in --help) echo '--safe-mode --tools --strict-mcp-config --no-session-persistence';; auth) exit 1;; *) echo '{"result":"no","is_error":true}';; esac`)
	if got := probe(context.Background(), profiles[0], dir); got.Status != "auth_required" {
		t.Fatal(got)
	}
	if _, err := runProvider(context.Background(), "claude", dir, "fixture"); err == nil {
		t.Fatal("error accepted")
	}
	cli(t, dir, "codex", `echo '{"type":"item.completed","item":{"type":"agent_message","text":"partial"}}'`)
	if _, err := runProvider(context.Background(), "codex", dir, "fixture"); err == nil {
		t.Fatal("partial accepted")
	}
}

func TestUpgradeAndReadBundledReference(t *testing.T) {
	bin := t.TempDir()
	t.Setenv("PATH", bin)
	data := t.TempDir()
	legacy := filepath.Join(data, "agent", "bundle-legacy")
	if err := os.MkdirAll(legacy, 0700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(legacy, "manifest.json"), []byte(`[{"id":"develop","version":"1"}]`), 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(data, "agent", "receipt.json"), []byte(`{"selected":"claude","bundles":{"claude":"bundle-legacy"}}`), 0600); err != nil {
		t.Fatal(err)
	}
	cli(t, bin, "claude", `case "$1" in
--help) echo '--safe-mode --tools --strict-mcp-config --no-session-persistence';;
auth) echo '{"loggedIn":true}';;
*) body=$(/bin/cat)
case "$body" in
*'[project-guides/guides/prd-writing-guide.md]'*) echo '{"result":"guide delivered"}';;
*'invalid fixture'*) echo '{"result":"{\"vibe_read_guides\":[\"../private\"]}"}';;
*) echo '{"result":"{\"vibe_read_guides\":[\"guides/prd-writing-guide.md\"]}"}';;
esac;;
esac`)
	r, err := New(data)
	if err != nil {
		t.Fatal(err)
	}
	if _, err = r.Ask(context.Background(), "", "fixture"); err == nil {
		t.Fatal("accepted legacy bundle")
	}
	if _, err = r.configure(context.Background(), "claude", true); err != nil {
		t.Fatal(err)
	}
	if _, err = os.Stat(legacy); !errors.Is(err, os.ErrNotExist) {
		t.Fatal("old generation not retired")
	}
	entries, err := os.ReadDir(filepath.Join(r.base, r.state.Bundles["claude"]))
	if err != nil {
		t.Fatal(err)
	}
	var ids []string
	for _, e := range entries {
		if e.IsDir() {
			ids = append(ids, e.Name())
		}
	}
	if strings.Join(ids, ",") != "project-guides,vibe-workflow" {
		t.Fatal(ids)
	}
	if got, err := r.Ask(context.Background(), "", "fixture"); err != nil || got != "guide delivered" {
		t.Fatal(got, err)
	}
	if _, err := r.Ask(context.Background(), "", "invalid fixture"); err == nil {
		t.Fatal("accepted foreign guide path")
	}
}
