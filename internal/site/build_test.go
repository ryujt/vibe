package site

import (
	"context"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func fixture(t *testing.T, script bool) (*Builder, string) {
	t.Helper()
	b := NewBuilder(t.TempDir())
	t.Cleanup(b.Close)
	dir := t.TempDir()
	write(t, filepath.Join(dir, "index.html"), "<h1>지도</h1>")
	if script {
		write(t, filepath.Join(dir, "app.js"), "const ready = true;")
	}
	return b, dir
}
func write(t *testing.T, file, content string) {
	t.Helper()
	if err := os.WriteFile(file, []byte(content), 0600); err != nil {
		t.Fatal(err)
	}
}
func assertReady(t *testing.T, b *Builder, dir string, want bool) {
	t.Helper()
	status, err := b.Status("p", dir)
	if err != nil {
		t.Fatal(err)
	}
	if status.Ready != want {
		t.Fatal(status)
	}
	_, err = b.Run("p", dir)
	if (err == nil) != want {
		t.Fatal("run disagrees with status", err, status)
	}
}

func TestStaticLaunchAndEvidence(t *testing.T) {
	b, dir := fixture(t, false)
	ctx := context.Background()
	assertReady(t, b, dir, false)
	result, err := b.Build(ctx, "p", dir)
	if err != nil || !result.Ready {
		t.Fatal(result, err)
	}
	assertReady(t, b, dir, true)
	url, err := b.Run("p", dir)
	if err != nil {
		t.Fatal(err)
	}
	duplicate, err := b.Run("p", dir)
	if err != nil || duplicate != url {
		t.Fatal(duplicate, err)
	}
	resp, err := http.Get(url)
	if err != nil {
		t.Fatal(err)
	}
	body, err := io.ReadAll(resp.Body)
	resp.Body.Close()
	if err != nil || string(body) != "<h1>지도</h1>" {
		t.Fatal(string(body), err)
	}
	r, err := b.load("p")
	if err != nil {
		t.Fatal(err)
	}
	write(t, filepath.Join(b.buildDir("p"), r.Output, "index.html"), "changed")
	assertReady(t, b, dir, false)
	if _, err = b.Build(ctx, "p", dir); err != nil {
		t.Fatal(err)
	}
	assertReady(t, b, dir, true)
	write(t, filepath.Join(dir, "index.html"), "updated")
	assertReady(t, b, dir, false)
	write(t, filepath.Join(dir, "index.html"), "<h1>지도</h1>")
	r.Profile = "obsolete"
	if err = b.save("p", r); err != nil {
		t.Fatal(err)
	}
	assertReady(t, b, dir, false)
}

func TestInterruptedAndFailedBuildInvalidateSuccess(t *testing.T) {
	b, dir := fixture(t, false)
	_, err := b.Build(context.Background(), "p", dir)
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if _, err = b.Build(ctx, "p", dir); err == nil {
		t.Fatal("cancelled build succeeded")
	}
	restarted := NewBuilder(b.data)
	defer restarted.Close()
	assertReady(t, restarted, dir, false)
	r, err := b.load("p")
	if err != nil || r.Phase != "failed" {
		t.Fatal(r, err)
	}
	r.Phase = "building"
	if err = b.save("p", r); err != nil {
		t.Fatal(err)
	}
	status, err := restarted.Status("p", dir)
	if err != nil || !strings.Contains(status.Detail, "중단") {
		t.Fatal(status, err)
	}
	if _, err = restarted.Build(context.Background(), "p", dir); err != nil {
		t.Fatal(err)
	}
	assertReady(t, restarted, dir, true)
}

func TestNodeVersionPartOfReceipt(t *testing.T) {
	b, dir := fixture(t, true)
	_, version := b.node(context.Background())
	if version == "" {
		t.Skip("테스트 호스트에 Node.js 22 이상이 없음")
	}
	state, err := b.Build(context.Background(), "p", dir)
	if err != nil || !state.Ready {
		t.Fatal(state, err)
	}
	assertReady(t, b, dir, true)
	r, err := b.load("p")
	if err != nil {
		t.Fatal(err)
	}
	r.Tool = "v0.0.0"
	if err = b.save("p", r); err != nil {
		t.Fatal(err)
	}
	assertReady(t, b, dir, false)
	write(t, filepath.Join(dir, "app.js"), "function {")
	if _, err = b.Build(context.Background(), "p", dir); err == nil {
		t.Fatal("invalid JS accepted")
	}
	assertReady(t, b, dir, false)
}

func TestApprovalRecoveryAndRetry(t *testing.T) {
	if !installSupported() {
		t.Skip("이 OS는 macOS 설치 승인을 제공하지 않음")
	}
	b, dir := fixture(t, true)
	ctx := context.Background()
	realPath := os.Getenv("PATH")
	t.Setenv("PATH", t.TempDir())
	build, err := b.Build(ctx, "p", dir)
	if err != nil || build.Approval == nil {
		t.Fatal(build, err)
	}
	id := build.Approval.ID
	restarted := NewBuilder(b.data)
	defer restarted.Close()
	status, err := restarted.Status("p", dir)
	if err != nil || status.Approval.ID != id {
		t.Fatal(status, err)
	}
	if _, err = restarted.Decide(ctx, "foreign", dir, id, true); err == nil {
		t.Fatal("cross-project approval accepted")
	}
	declined, err := restarted.Decide(ctx, "p", dir, id, false)
	if err != nil || declined.Approval != nil {
		t.Fatal(declined, err)
	}
	again, err := restarted.Decide(ctx, "p", dir, id, true)
	if err != nil || again != declined {
		t.Fatal(again, err)
	}
	build, err = restarted.Build(ctx, "p", dir)
	if err != nil || build.Approval.ID == id {
		t.Fatal(build, err)
	}
	// Inject the precise checkpoint written before invoking an external installer.
	r, err := restarted.load("p")
	if err != nil {
		t.Fatal(err)
	}
	r.Phase = "installing"
	r.Decisions[r.Plan.ID] = true
	if err = restarted.save("p", r); err != nil {
		t.Fatal(err)
	}
	recovering := NewBuilder(b.data)
	defer recovering.Close()
	status, err = recovering.Status("p", dir)
	if err != nil || !status.Approval.Recheck {
		t.Fatal(status, err)
	}
	newPlan, err := recovering.Decide(ctx, "p", dir, r.Plan.ID, true)
	if err != nil || newPlan.Approval == nil || newPlan.Approval.ID == r.Plan.ID {
		t.Fatal(newPlan, err)
	}
	t.Setenv("PATH", realPath)
	if path, _ := recovering.node(ctx); path == "" {
		return
	}
	built, err := recovering.Decide(ctx, "p", dir, newPlan.Approval.ID, true)
	if err != nil || !built.Ready {
		t.Fatal(built, err)
	}
	again, err = recovering.Decide(ctx, "p", dir, newPlan.Approval.ID, false)
	if err != nil || !again.Ready {
		t.Fatal(again, err)
	}
}

func TestOfficialMacNodeInstall(t *testing.T) {
	if os.Getenv("VIBE_TEST_NODE_DOWNLOAD") != "1" || !installSupported() {
		t.Skip("VIBE_TEST_NODE_DOWNLOAD=1로 macOS 공식 배포 파일을 사용")
	}
	b, dir := fixture(t, true)
	t.Setenv("PATH", t.TempDir())
	ctx := context.Background()
	state, err := b.Build(ctx, "p", dir)
	if err != nil || state.Approval == nil {
		t.Fatal(state, err)
	}
	result, err := b.Decide(ctx, "p", dir, state.Approval.ID, true)
	if err != nil || !result.Ready {
		t.Fatal(result, err)
	}
	_, version := b.node(ctx)
	if version != "v"+nodeVersion {
		t.Fatal(version)
	}
	assertReady(t, b, dir, true)
}

func TestOutputDirectoryReplacementAndActiveStatus(t *testing.T) {
	b, dir := fixture(t, false)
	ctx := context.Background()
	_, err := b.Build(ctx, "p", dir)
	if err != nil {
		t.Fatal(err)
	}
	r, err := b.load("p")
	if err != nil {
		t.Fatal(err)
	}
	target := filepath.Join(b.buildDir("p"), r.Output)
	if err = os.RemoveAll(target); err != nil {
		t.Fatal(err)
	}
	if err = os.Symlink(dir, target); err != nil {
		t.Fatal(err)
	}
	assertReady(t, b, dir, false)
	if _, err = b.Build(ctx, "p", dir); err != nil {
		t.Fatal(err)
	}
	assertReady(t, b, dir, true)
	lock := b.job("p")
	lock.Lock()
	r.Phase = "building"
	r.Detail = "빌드 중"
	if err = b.save("p", r); err != nil {
		lock.Unlock()
		t.Fatal(err)
	}
	status, err := b.Status("p", dir)
	if err != nil || status.Ready || status.Detail != "빌드 중" {
		lock.Unlock()
		t.Fatal(status, err)
	}
	if _, err = b.Run("p", dir); err == nil {
		lock.Unlock()
		t.Fatal("started during build")
	}
	lock.Unlock()
}
