package workspace

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"reflect"
	"regexp"
	"slices"
	"sync"
	"testing"
)

type fixture struct {
	*Store
	data string
}

func newFixture(t *testing.T) fixture {
	t.Helper()
	base := t.TempDir()
	data := filepath.Join(base, "data")
	store, err := New(data)
	if err != nil {
		t.Fatal(err)
	}
	if err = store.SetRoot(filepath.Join(base, "프로젝트")); err != nil {
		t.Fatal(err)
	}
	return fixture{store, data}
}

func (f fixture) project(t *testing.T, name string) Project {
	t.Helper()
	p, err := f.CreateProject(name, "")
	if err != nil {
		t.Fatal(err)
	}
	return p
}

func TestRegistrationAndRecovery(t *testing.T) {
	f := newFixture(t)
	a := f.project(t, "동네 지도")
	usedRoot := f.Root()
	if !regexp.MustCompile("^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$").MatchString(a.ID) || a.Path != filepath.Join(usedRoot, a.ID) {
		t.Fatalf("unexpected project %+v", a)
	}
	alias := filepath.Join(t.TempDir(), "별칭")
	must(t, os.Symlink(a.Path, alias))
	p, err := f.CreateProject("다른 이름", alias)
	must(t, err)
	if p != a {
		t.Fatalf("registered twice: %+v", p)
	}
	must(t, f.SetRoot(filepath.Join(t.TempDir(), "next")))
	b := f.project(t, a.Name)
	if b.Path == a.Path || filepath.Dir(b.Path) == usedRoot {
		t.Fatal("new root ignored")
	}
	store, err := New(f.data)
	must(t, err)
	all, err := store.Projects()
	must(t, err)
	if !slices.Equal(all, []Project{a, b}) {
		t.Fatal(all)
	}
	must(t, os.Rename(a.Path, a.Path+".moved"))
	must(t, os.Mkdir(a.Path, 0700))
	if _, err = store.ProjectPath(a.ID); !errors.Is(err, errLocation) {
		t.Fatalf("replaced path accepted: %v", err)
	}
	if _, err = store.SaveDocument(a.ID, "flow", "hello", "missing"); !errors.Is(err, errLocation) {
		t.Fatalf("replacement writable: %v", err)
	}
	if _, err = store.CreateProject("new", a.Path); !errors.Is(err, errLocation) {
		t.Fatalf("replacement reconnected: %v", err)
	}
	if _, err = store.Reconnect(a.ID, b.Path); !errors.Is(err, errLocation) {
		t.Fatal("unrelated folder accepted", err)
	}
	reconnected, err := store.Reconnect(a.ID, a.Path+".moved")
	must(t, err)
	if reconnected.ID != a.ID || reconnected.Path == a.Path {
		t.Fatal(reconnected)
	}
	_, err = store.SaveDocument(a.ID, "flow", "복구", "missing")
	must(t, err)
	p, err = store.CreateProject("다른 이름", reconnected.Path)
	must(t, err)
	if p != reconnected {
		t.Fatal("duplicate after reconnect", p)
	}
}

func TestChatsAndAtomicTurns(t *testing.T) {
	f := newFixture(t)
	a := f.project(t, "A")
	b := f.project(t, "B")
	chats, err := f.Chats(a.ID)
	must(t, err)
	first := chats[0]
	next, err := f.CreateChat(a.ID, "")
	must(t, err)
	if _, err = f.Messages(b.ID, next.ID); !errors.Is(err, errMissing) {
		t.Fatal("foreign chat", err)
	}
	const writers = 12
	var wg sync.WaitGroup
	for i := 0; i < writers; i++ {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			if err := f.AddTurn(a.ID, first.ID, "one", "메모", "답변"); err != nil {
				t.Error(err)
			}
		}(i)
	}
	wg.Wait()
	if err = f.AddTurn(a.ID, first.ID, "one", "변경", "답변"); !errors.Is(err, errInvalid) {
		t.Fatal(err)
	}
	must(t, f.AppendMessage(a.ID, next.ID, "user", "독립 대화"))
	store, err := New(f.data)
	must(t, err)
	input, reply, found, err := store.TurnResult(a.ID, first.ID, "one")
	must(t, err)
	if !found || input != "메모" || reply != "답변" {
		t.Fatal(input, reply, found)
	}
	msg, err := store.Messages(a.ID, first.ID)
	must(t, err)
	if !slices.Equal(msg, []Message{{"user", "메모"}, {"assistant", "답변"}}) {
		t.Fatal(msg)
	}
}

func TestDocumentConflictsAndExternalChanges(t *testing.T) {
	f := newFixture(t)
	a := f.project(t, "문서")
	doc, err := f.ReadDocument(a.ID, "flow")
	must(t, err)
	if doc.Revision != "missing" {
		t.Fatal(doc)
	}
	items, err := os.ReadDir(a.Path)
	must(t, err)
	if len(items) != 0 {
		t.Fatal("reading created a file")
	}
	out := make(chan error, 2)
	for _, body := range []string{"첫 초안", "다른 초안"} {
		go func(body string) { _, e := f.SaveDocument(a.ID, "flow", body, doc.Revision); out <- e }(body)
	}
	success, conflicts := 0, 0
	for range 2 {
		e := <-out
		switch {
		case e == nil:
			success++
		case errors.Is(e, errConflict):
			conflicts++
		default:
			t.Fatal(e)
		}
	}
	if success != 1 || conflicts != 1 {
		t.Fatal(success, conflicts)
	}
	doc, err = f.ReadDocument(a.ID, "flow")
	must(t, err)
	path := filepath.Join(a.Path, "docs", "flow.md")
	must(t, os.WriteFile(path, []byte("외부 변경"), 0600))
	_, err = f.SaveDocument(a.ID, "flow", "오래된 초안", doc.Revision)
	if !errors.Is(err, errConflict) {
		t.Fatal(err)
	}
	doc, err = f.ReadDocument(a.ID, "flow")
	must(t, err)
	if doc.Content != "외부 변경" {
		t.Fatal(doc)
	}
	unchanged, err := f.SaveDocument(a.ID, "flow", doc.Content, doc.Revision)
	must(t, err)
	if !reflect.DeepEqual(unchanged, doc) {
		t.Fatal(unchanged)
	}
}

func TestDocumentBoundaries(t *testing.T) {
	f := newFixture(t)
	a := f.project(t, "링크")
	outside := t.TempDir()
	must(t, os.WriteFile(filepath.Join(outside, "system.md"), []byte("private"), 0600))
	docs := filepath.Join(a.Path, "docs")
	must(t, os.Symlink(outside, docs))
	if _, err := f.ReadDocument(a.ID, "system"); err == nil {
		t.Fatal("read followed an external directory")
	}
	if _, err := f.SaveDocument(a.ID, "system", "corruption", "missing"); err == nil {
		t.Fatal("write followed an external directory")
	}
	must(t, os.Remove(docs))
	must(t, os.Mkdir(docs, 0700))
	must(t, os.Symlink(filepath.Join(outside, "system.md"), filepath.Join(docs, "system.md")))
	if _, err := f.ReadDocument(a.ID, "system"); err == nil {
		t.Fatal("read followed a symlink")
	}
	if _, err := f.SaveDocument(a.ID, "../bad", "invalid", "missing"); !errors.Is(err, errMissing) {
		t.Fatal(err)
	}
}

func TestHTTPWorkspace(t *testing.T) {
	f := newFixture(t)
	mux := http.NewServeMux()
	f.Register(mux)
	server := httptest.NewServer(mux)
	defer server.Close()
	call := func(method, url string, body any, status int, result any) {
		t.Helper()
		var buf bytes.Buffer
		if body != nil {
			must(t, json.NewEncoder(&buf).Encode(body))
		}
		req, err := http.NewRequest(method, server.URL+url, &buf)
		must(t, err)
		resp, err := server.Client().Do(req)
		must(t, err)
		defer resp.Body.Close()
		if resp.StatusCode != status {
			b, _ := io.ReadAll(resp.Body)
			t.Fatalf("%s %s: %d %s", method, url, resp.StatusCode, b)
		}
		if result != nil {
			must(t, json.NewDecoder(resp.Body).Decode(result))
		}
	}
	var all []Project
	call("GET", "/api/projects", nil, 200, &all)
	if all == nil || len(all) > 0 {
		t.Fatal(all)
	}
	var a Project
	call("POST", "/api/projects", map[string]string{"name": "A"}, 201, &a)
	path := fmt.Sprintf("/api/projects/%s", a.ID)
	var chats []Chat
	call("GET", path+"/chats", nil, 200, &chats)
	if len(chats) != 1 {
		t.Fatal(chats)
	}
	var next Chat
	call("POST", path+"/chats", nil, 201, &next)
	var msgs []Message
	call("GET", path+"/chats/"+next.ID+"/messages", nil, 200, &msgs)
	if msgs == nil {
		t.Fatal(msgs)
	}
	route := path + "/documents/requirements"
	var d Document
	call("GET", route, nil, 200, &d)
	if d.ID != "requirements" {
		t.Fatal(d)
	}
	payload := map[string]string{"content": "요구", "revision": d.Revision}
	call("PUT", route, payload, 200, &d)
	call("PUT", route, payload, 409, nil)
	call("PUT", route, map[string]string{"content": "누락"}, 400, nil)
	call("GET", path+"/documents/unknown", nil, 404, nil)
}

func must(t *testing.T, err error) {
	t.Helper()
	if err != nil {
		t.Fatal(err)
	}
}

func TestDocumentJournalRecovery(t *testing.T) {
	f := newFixture(t)
	project := f.project(t, "저장 복원")
	for _, test := range []struct {
		docID    string
		replaced bool
	}{{"flow", true}, {"system", false}} {
		state, err := f.read()
		must(t, err)
		p, err := state.project(project.ID)
		must(t, err)
		entry := documentEdit{Document: test.docID, Before: "missing", After: revisionOf([]byte("복원")), Status: "pending", Draft: "복원"}
		p.Revisions = append(p.Revisions, entry)
		must(t, f.write(state))
		if test.replaced {
			path := filepath.Join(project.Path, "docs")
			must(t, os.MkdirAll(path, 0755))
			must(t, os.WriteFile(filepath.Join(path, test.docID+".md"), []byte("복원"), 0600))
		}
		reopened, err := New(f.data)
		must(t, err)
		doc, err := reopened.ReadDocument(project.ID, test.docID)
		must(t, err)
		if test.replaced && (doc.Content != "복원" || doc.Draft != "") {
			t.Fatal(doc)
		}
		if !test.replaced && (doc.Content != "" || doc.Draft != "복원" || doc.DraftRevision != "missing") {
			t.Fatal(doc)
		}
		state, err = reopened.read()
		must(t, err)
		p, err = state.project(project.ID)
		must(t, err)
		if p.Revisions[len(p.Revisions)-1].Status == "pending" {
			t.Fatal("unresolved pending edit")
		}
	}
}

func TestDocumentRequestHistory(t *testing.T) {
	f := newFixture(t)
	p := f.project(t, "문맥")
	doc, err := f.SaveDocumentEdit(p.ID, "flow", "초안", "missing", "동선을 작성해 줘")
	must(t, err)
	current, err := f.SaveDocumentEdit(p.ID, "flow", "초안", doc.Revision, "최신인지 봐 줘")
	must(t, err)
	if current.Revision != doc.Revision || len(current.History) != 2 || current.History[0].Status != "unchanged" {
		t.Fatal(current)
	}
	_, err = f.SaveDocumentEdit(p.ID, "flow", "이전 초안의 수정", "missing", "목적지를 추가해 줘")
	if !errors.Is(err, errConflict) {
		t.Fatal(err)
	}
	reopened, err := New(f.data)
	must(t, err)
	current, err = reopened.ReadDocument(p.ID, "flow")
	must(t, err)
	if len(current.History) != 3 || current.History[0].Input != "목적지를 추가해 줘" || current.Draft != "이전 초안의 수정" {
		t.Fatal(current)
	}
	other, err := reopened.ReadDocument(p.ID, "system")
	must(t, err)
	if len(other.History) != 0 {
		t.Fatal(other)
	}
}

func TestOlderCatalogIsBoundOnce(t *testing.T) {
	f := newFixture(t)
	p := f.project(t, "기존 등록")
	state, err := f.read()
	must(t, err)
	row, err := state.project(p.ID)
	must(t, err)
	row.Identity = ""
	row.Chats = nil
	must(t, f.write(state))
	reopened, err := New(f.data)
	must(t, err)
	chats, err := reopened.Chats(p.ID)
	must(t, err)
	if len(chats) != 1 {
		t.Fatal(chats)
	}
	must(t, os.Rename(p.Path, p.Path+".saved"))
	must(t, os.Mkdir(p.Path, 0700))
	_, err = reopened.ProjectPath(p.ID)
	if !errors.Is(err, errLocation) {
		t.Fatal("replacement accepted after migration", err)
	}
}
