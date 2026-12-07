package site

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"mime"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"time"
)

type Approval struct {
	ID      string `json:"id"`
	Program string `json:"program"`
	Version string `json:"version"`
	Source  string `json:"source"`
	Scope   string `json:"scope"`
	Recheck bool   `json:"recheck,omitempty"`
}
type Build struct {
	Ready    bool      `json:"ready"`
	Detail   string    `json:"detail"`
	Approval *Approval `json:"approval,omitempty"`
}

const webProfile = "static-web-v1"

type receipt struct {
	Input, Output, Tool, Profile, Phase, Detail string
	Plan                                        *Approval
	Decisions                                   map[string]bool
}
type preview struct {
	server      *http.Server
	url, digest string
}
type Builder struct {
	data     string
	mu       sync.Mutex
	previews map[string]preview
	jobs     sync.Map
	toolMu   sync.Mutex
}

func NewBuilder(data string) *Builder {
	return &Builder{data: data, previews: map[string]preview{}}
}
func (b *Builder) Close() {
	b.mu.Lock()
	defer b.mu.Unlock()
	for _, p := range b.previews {
		p.server.Close()
	}
}
func (b *Builder) buildDir(id string) string { return filepath.Join(b.data, "builds", id) }
func (b *Builder) job(id string) *sync.Mutex {
	v, _ := b.jobs.LoadOrStore(id, &sync.Mutex{})
	return v.(*sync.Mutex)
}

func (b *Builder) load(id string) (receipt, error) {
	var r receipt
	raw, err := os.ReadFile(filepath.Join(b.buildDir(id), "current.json"))
	if os.IsNotExist(err) {
		return r, nil
	}
	if err != nil {
		return r, err
	}
	if err = json.Unmarshal(raw, &r); err != nil {
		return r, err
	}
	if r.Phase == "" && r.Output != "" {
		r.Phase = "ready"
		r.Profile = webProfile
	}
	if r.Phase == "ready" {
		hash, err := hex.DecodeString(r.Output)
		if err != nil || len(hash) != 32 {
			return r, errors.New("빌드 기록이 손상되었습니다")
		}
	}
	return r, nil
}

func (b *Builder) save(id string, r receipt) error {
	base := b.buildDir(id)
	if err := os.MkdirAll(base, 0700); err != nil {
		return err
	}
	dir, err := os.OpenRoot(base)
	if err != nil {
		return err
	}
	defer dir.Close()
	raw, err := json.Marshal(r)
	if err != nil {
		return err
	}
	return atomic(dir, "current.json", raw)
}

func requiresNode(src Snapshot) bool {
	for name := range src {
		if script(name) {
			return true
		}
	}
	return false
}

func script(name string) bool {
	ext := strings.ToLower(filepath.Ext(name))
	return ext == ".js" || ext == ".mjs"
}

func (b *Builder) plan() *Approval {
	return &Approval{ID: randomID(), Program: "Node.js", Version: nodeVersion, Source: nodeURL(), Scope: filepath.Join(b.data, "tools")}
}

func (b *Builder) check(id string, src Snapshot, observeActivity bool) (receipt, Snapshot, Build, error) {
	r, err := b.load(id)
	if err != nil {
		return r, nil, Build{}, err
	}
	status := Build{Detail: r.Detail}
	switch r.Phase {
	case "":
		status.Detail = "빌드 전"
	case "ready":
		if r.Input != src.Digest() || r.Profile != webProfile {
			status.Detail = "입력 또는 실행 프로필 변경 · 다시 빌드해 주세요"
			break
		}
		tool := "static-v1"
		if requiresNode(src) {
			_, tool = b.node(context.Background())
		}
		if tool != r.Tool {
			status.Detail = "검증 도구 변경 · 다시 빌드해 주세요"
			break
		}
		artifact := filepath.Join(b.buildDir(id), r.Output)
		info, e := os.Lstat(artifact)
		if e != nil || !info.IsDir() {
			status.Detail = "산출물 변경 · 다시 빌드해 주세요"
			break
		}
		assets, e := Read(artifact)
		if e != nil || assets.Digest() != r.Output {
			status.Detail = "산출물 변경 · 다시 빌드해 주세요"
			break
		}
		return r, assets, Build{Ready: true, Detail: "빌드 완료"}, nil
	case "approval", "installing":
		if r.Input != src.Digest() || r.Profile != webProfile || r.Plan == nil {
			status.Detail = "설치 계획의 입력 변경 · 다시 빌드해 주세요"
			break
		}
		plan := *r.Plan
		if plan.Version != nodeVersion || plan.Source != nodeURL() || plan.Scope != filepath.Join(b.data, "tools") {
			status.Detail = "설치 계획이 변경되었습니다. 다시 빌드해 주세요"
			break
		}
		plan.Recheck = r.Phase == "installing"
		if plan.Recheck && observeActivity {
			lock := b.job(id)
			if !lock.TryLock() {
				status.Detail = "승인한 Node.js 설치 또는 재검사 진행 중"
				break
			}
			lock.Unlock()
		}
		status.Approval = &plan
	case "building":
		lock := b.job(id)
		if lock.TryLock() {
			lock.Unlock()
			status.Detail = "이전 빌드가 중단되었습니다. 다시 빌드해 주세요"
		}
	case "failed", "declined":
	default:
		return r, nil, Build{}, errors.New("알 수 없는 빌드 상태입니다")
	}
	return r, nil, status, nil
}

func (b *Builder) Status(id, dir string) (Build, error) { return b.status(id, dir, true) }
func (b *Builder) status(id, dir string, observeActivity bool) (Build, error) {
	src, err := Read(dir)
	if err != nil {
		return Build{}, err
	}
	_, _, status, err := b.check(id, src, observeActivity)
	return status, err
}

func (b *Builder) Build(ctx context.Context, id, dir string) (Build, error) {
	lock := b.job(id)
	lock.Lock()
	defer lock.Unlock()
	r, err := b.load(id)
	if err != nil {
		return Build{}, err
	}
	if r.Phase == "installing" || r.Phase == "approval" {
		status, e := b.status(id, dir, false)
		if e != nil {
			return Build{}, e
		}
		if status.Approval != nil {
			p, _ := b.node(ctx)
			if p == "" {
				return status, nil
			}
		}
	}
	return b.build(ctx, id, dir, r)
}

func (b *Builder) build(ctx context.Context, id, dir string, r receipt) (result Build, err error) {
	r = receipt{Phase: "building", Profile: webProfile, Detail: "빌드 중", Decisions: r.Decisions}
	if err = b.save(id, r); err != nil {
		return Build{}, err
	}
	defer func() {
		if err != nil {
			r.Phase = "failed"
			r.Detail = "빌드 실패 · " + err.Error()
			err = errors.Join(err, b.save(id, r))
		}
	}()
	src, err := Read(dir)
	if err != nil {
		return Build{}, err
	}
	if len(src["index.html"]) == 0 {
		return Build{}, errors.New("프로젝트 루트에 웹 앱의 index.html이 필요합니다")
	}
	r.Input = src.Digest()
	r.Tool = "static-v1"
	if requiresNode(src) {
		node, version := b.node(ctx)
		if err = ctx.Err(); err != nil {
			return Build{}, err
		}
		if node == "" {
			if !installSupported() {
				return Build{}, errors.New("JavaScript 검증에는 Node.js 22 이상이 필요합니다. 설치 후 다시 빌드해 주세요")
			}
			r.Phase = "approval"
			r.Detail = "JavaScript 파일의 문법을 검증할 Node.js가 필요합니다. 승인 후 이 빌드를 이어갑니다."
			r.Plan = b.plan()
			if err = b.save(id, r); err != nil {
				return Build{}, err
			}
			return Build{Detail: r.Detail, Approval: r.Plan}, nil
		}
		r.Tool = version
		for _, name := range src.Names() {
			if !script(name) {
				continue
			}
			cmd := exec.CommandContext(ctx, node, "--input-type=module", "--check")
			cmd.Env = []string{"LANG=C"}
			cmd.Stdin = strings.NewReader(string(src[name]))
			if out, e := cmd.CombinedOutput(); e != nil {
				return Build{}, fmt.Errorf("%s 문법 검사 실패: %.500s", name, out)
			}
		}
	}
	if err = b.publish(ctx, id, dir, src, r.Input); err != nil {
		return Build{}, err
	}
	r.Phase = "ready"
	r.Detail = "빌드 완료"
	r.Output = r.Input
	if err = b.save(id, r); err != nil {
		return Build{}, err
	}
	return Build{Ready: true, Detail: r.Detail}, nil
}

func (b *Builder) publish(ctx context.Context, id, dir string, src Snapshot, digest string) error {
	base := b.buildDir(id)
	stage, err := os.MkdirTemp(base, ".build-")
	if err != nil {
		return err
	}
	defer os.RemoveAll(stage)
	for _, n := range src.Names() {
		if err = ctx.Err(); err != nil {
			return err
		}
		file := filepath.Join(stage, n)
		if err = os.MkdirAll(filepath.Dir(file), 0700); err != nil {
			return err
		}
		if err = os.WriteFile(file, src[n], 0600); err != nil {
			return err
		}
	}
	fresh, err := Read(dir)
	if err != nil {
		return err
	}
	if fresh.Digest() != digest {
		return errors.New("빌드 도중 소스가 변경되었습니다")
	}
	target := filepath.Join(base, digest)
	info, err := os.Lstat(target)
	if err != nil && !os.IsNotExist(err) {
		return err
	}
	if err == nil {
		if info.IsDir() {
			existing, e := Read(target)
			if e != nil {
				return e
			}
			if existing.Digest() == digest {
				return ctx.Err()
			}
		}
		// target is confined to app-generated content-addressed outputs. RemoveAll
		// removes a replacement symlink itself and does not follow its target.
		if err = os.RemoveAll(target); err != nil {
			return err
		}
	}
	if err = ctx.Err(); err != nil {
		return err
	}
	return os.Rename(stage, target)
}

func (b *Builder) Decide(ctx context.Context, id, dir, planID string, approve bool) (Build, error) {
	lock := b.job(id)
	lock.Lock()
	defer lock.Unlock()
	r, err := b.load(id)
	if err != nil {
		return Build{}, err
	}
	status, err := b.status(id, dir, false)
	if err != nil {
		return Build{}, err
	}
	if r.Plan == nil || r.Plan.ID != planID || status.Approval == nil {
		if _, done := r.Decisions[planID]; done {
			return status, nil
		}
		return Build{}, errors.New("설치 요청이 만료되었습니다. 현재 빌드 상태를 확인해 주세요")
	}
	// Once an install has started, a repeated approval can only recheck it.
	recheck := r.Phase == "installing"
	if r.Decisions == nil {
		r.Decisions = make(map[string]bool)
	}
	if !recheck {
		r.Decisions[planID] = approve
		if !approve {
			r.Plan = nil
			r.Phase = "declined"
			r.Detail = "설치를 건너뛰었습니다. 빌드는 대기 중입니다."
			return Build{Detail: r.Detail}, b.save(id, r)
		}
		r.Phase = "installing"
		r.Detail = "승인한 설치 결과를 확인한 후 빌드를 이어갑니다."
		if err = b.save(id, r); err != nil {
			return Build{}, err
		}
	} else if !approve {
		return status, nil
	}
	b.toolMu.Lock()
	node, _ := b.node(ctx)
	if node == "" && !recheck {
		err = b.install(ctx)
		if err == nil {
			node, _ = b.node(ctx)
		}
	}
	b.toolMu.Unlock()
	if err != nil {
		return Build{}, err
	}
	if err = ctx.Err(); err != nil {
		return Build{}, err
	}
	if node == "" {
		r.Phase = "approval"
		r.Plan = b.plan()
		r.Detail = "사용 가능한 Node.js를 확인하지 못했습니다. 새 설치 시도는 다시 승인해 주세요."
		return Build{Detail: r.Detail, Approval: r.Plan}, b.save(id, r)
	}
	src, err := Read(dir)
	if err != nil {
		return Build{}, err
	}
	if src.Digest() != r.Input {
		return Build{}, errors.New("설치 중 소스가 변경되었습니다. 다시 빌드해 주세요")
	}
	return b.build(ctx, id, dir, r)
}

func (b *Builder) Run(id, dir string) (string, error) {
	lock := b.job(id)
	if !lock.TryLock() {
		return "", errors.New("빌드 상태가 변경되고 있습니다. 잠시 후 다시 시도해 주세요")
	}
	defer lock.Unlock()
	src, err := Read(dir)
	if err != nil {
		return "", err
	}
	r, assets, status, err := b.check(id, src, false)
	if err != nil {
		return "", err
	}
	if !status.Ready {
		return "", errors.New(status.Detail)
	}
	b.mu.Lock()
	defer b.mu.Unlock()
	if prev, ok := b.previews[id]; ok {
		if prev.digest == r.Output {
			return prev.url, nil
		}
		prev.server.Close()
	}
	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		return "", err
	}
	host := listener.Addr().String()
	key := "/" + randomID() + "/"
	mux := http.NewServeMux()
	mux.HandleFunc("GET "+key, func(w http.ResponseWriter, req *http.Request) {
		if req.Host != host {
			http.NotFound(w, req)
			return
		}
		name := strings.TrimPrefix(req.URL.Path, key)
		if name == "" {
			name = "index.html"
		}
		data, ok := assets[name]
		if !ok {
			http.NotFound(w, req)
			return
		}
		w.Header().Set("Content-Type", mime.TypeByExtension(filepath.Ext(name)))
		w.Header().Set("X-Content-Type-Options", "nosniff")
		w.Header().Set("Referrer-Policy", "no-referrer")
		w.Header().Set("Cache-Control", "no-store")
		w.Write(data)
	})
	server := &http.Server{Handler: mux, ReadHeaderTimeout: 5 * time.Second}
	url := "http://" + host + key
	b.previews[id] = preview{server, url, r.Output}
	go server.Serve(listener)
	return url, nil
}
