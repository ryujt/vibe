package main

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

	"vibe/internal/site"
	"vibe/internal/workspace"
)

type replyFunc func(context.Context, string, string) (string, error)

func (f replyFunc) Ask(ctx context.Context, dir, p string) (string, error) { return f(ctx, dir, p) }

func TestTurnAndDocumentIntegration(t *testing.T) {
	data := t.TempDir()
	store, err := workspace.New(data)
	if err != nil {
		t.Fatal(err)
	}
	if err = store.SetRoot(t.TempDir()); err != nil {
		t.Fatal(err)
	}
	project, err := store.CreateProject("한국어 앱", "")
	if err != nil {
		t.Fatal(err)
	}
	chats, err := store.Chats(project.ID)
	if err != nil || len(chats) != 1 {
		t.Fatal(chats, err)
	}
	count := 0
	builder := site.NewBuilder(data)
	defer builder.Close()
	s := service{store: store, data: data, builds: builder, agents: replyFunc(func(ctx context.Context, dir, p string) (string, error) {
		count++
		if dir != project.Path {
			t.Fatal(dir)
		}
		if strings.Contains(p, "Markdown") {
			if !strings.Contains(p, "간단한 앱") {
				t.Fatal("missing requirements")
			}
			return "# 요구사항\n간단한 앱", nil
		}
		return `{"reply":"화면을 만들었습니다","files":[{"path":"index.html","content":"<h1>안녕</h1>"}]}`, nil
	})}
	mux := http.NewServeMux()
	s.register(mux)
	prefix := "/api/projects/" + project.ID
	call := func(path, input string, code int) string {
		t.Helper()
		w := httptest.NewRecorder()
		mux.ServeHTTP(w, httptest.NewRequest("POST", prefix+path, strings.NewReader(input)))
		if w.Code != code {
			t.Fatalf("%s: %d %s", path, w.Code, w.Body.String())
		}
		return w.Body.String()
	}
	turn := "/chats/" + chats[0].ID + "/turns"
	call(turn, `{"input":"간단한 앱","requestId":"one"}`, 200)
	call(turn, `{"input":"간단한 앱","requestId":"one"}`, 200)
	if count != 1 {
		t.Fatal(count)
	}
	call(turn, `{"input":"다른 앱","requestId":"one"}`, 409)
	call("/documents/requirements/generate", `{"revision":"missing","input":"기록"}`, 200)
	call("/documents/requirements/generate", `{"revision":"missing","input":"오래된 개정"}`, 409)
	call("/build", "{}", 200)
	var launch struct{ URL string }
	json.Unmarshal([]byte(call("/run", "{}", 200)), &launch)
	res, err := http.Get(launch.URL)
	if err != nil {
		t.Fatal(err)
	}
	res.Body.Close()
	if res.StatusCode != 200 {
		t.Fatal(res.Status)
	}
	list, err := s.listJobs(project.ID, chats[0].ID)
	if err != nil || len(list) != 1 || list[0].Status != "completed" {
		t.Fatal(list, err)
	}
	if err = s.replay(project.ID, 0, func(e projectEvent) error {
		if e.Seq == 0 {
			return errors.New("missing cursor")
		}
		return nil
	}); err != nil {
		t.Fatal(err)
	}
	if got, _ := os.ReadFile(filepath.Join(project.Path, "index.html")); string(got) != "<h1>안녕</h1>" {
		t.Fatal(string(got))
	}
}
func TestSessionGuard(t *testing.T) {
	host := "localhost:4000"
	token, session, key := secret(), secret(), secret()
	handler := guarded(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { w.WriteHeader(204) }), host, token, session, key)
	req := func(method, path, origin string, c *http.Cookie) *httptest.ResponseRecorder {
		r := httptest.NewRequest(method, "http://"+host+path, nil)
		if c != nil {
			r.AddCookie(c)
		}
		r.Header.Set("Origin", origin)
		r.Header.Set("Content-Type", "application/json")
		w := httptest.NewRecorder()
		handler.ServeHTTP(w, r)
		return w
	}
	if req("GET", "/", "", nil).Code != 403 {
		t.Fatal("missing session accepted")
	}
	w := req("GET", "/open/"+token, "", nil)
	cookies := w.Result().Cookies()
	if len(cookies) != 1 || !cookies[0].HttpOnly {
		t.Fatal(w.Header())
	}
	if len(req("GET", "/open/"+token, "", nil).Result().Cookies()) != 0 {
		t.Fatal("reused launch")
	}
	for origin, code := range map[string]int{"http://" + host: 204, "http://127.0.0.1:12345": 403} {
		if req("POST", "/api/settings", origin, cookies[0]).Code != code {
			t.Fatal(origin)
		}
	}
}
func TestCancelSurvivesDisconnect(t *testing.T) {
	data := t.TempDir()
	store, _ := workspace.New(data)
	if err := store.SetRoot(t.TempDir()); err != nil {
		t.Fatal(err)
	}
	p, err := store.CreateProject("취소", "")
	if err != nil {
		t.Fatal(err)
	}
	chats, _ := store.Chats(p.ID)
	chat := chats[0].ID
	began := make(chan struct{})
	s := service{data: data, store: store, agents: replyFunc(func(ctx context.Context, _, _ string) (string, error) {
		close(began)
		<-ctx.Done()
		return "", ctx.Err()
	})}
	m := http.NewServeMux()
	s.register(m)
	prefix := "/api/projects/" + p.ID + "/chats/" + chat
	ctx, disconnect := context.WithCancel(context.Background())
	defer disconnect()
	done := make(chan struct{})
	go func() {
		defer close(done)
		req := httptest.NewRequest("POST", prefix+"/turns", strings.NewReader(`{"input":"작업","requestId":"job1"}`)).WithContext(ctx)
		m.ServeHTTP(httptest.NewRecorder(), req)
	}()
	select {
	case <-began:
	case <-time.After(3 * time.Second):
		t.Fatal("not running")
	}
	disconnect()
	list, err := s.listJobs(p.ID, chat)
	if err != nil || list[0].Status != "running" {
		t.Fatal(list, err)
	}
	m.ServeHTTP(httptest.NewRecorder(), httptest.NewRequest("POST", prefix+"/jobs/job1/cancel", nil))
	select {
	case <-done:
	case <-time.After(3 * time.Second):
		t.Fatal("not cancelled")
	}
	list, err = s.listJobs(p.ID, chat)
	if err != nil || list[0].Status != "cancelled" {
		t.Fatal(list, err)
	}
}
