// Vibe serves a private, local web interface for working with installed coding agents.
package main

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"embed"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io/fs"
	"log"
	"mime"
	"net"
	"net/http"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"

	"vibe/internal/agent"
	"vibe/internal/site"
	"vibe/internal/workspace"
)

//go:embed web/*
var webFiles embed.FS

func secret() string { var v [32]byte; rand.Read(v[:]); return hex.EncodeToString(v[:]) }

func guarded(next http.Handler, host, launch, session, activation string) http.Handler {
	cookieName := "vibe_" + strings.ReplaceAll(host, ":", "_")
	var lock sync.Mutex
	tokens := map[string]time.Time{launch: time.Now().Add(24 * time.Hour)}
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("X-Content-Type-Options", "nosniff")
		w.Header().Set("Referrer-Policy", "no-referrer")
		w.Header().Set("Cache-Control", "no-store")
		w.Header().Set("Content-Security-Policy", "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'")
		if r.Host != host {
			http.Error(w, "잘못된 호스트입니다.", 403)
			return
		}
		if r.Method == "POST" && r.URL.Path == "/activate" && r.Header.Get("Origin") == "" && subtle.ConstantTimeCompare([]byte(r.Header.Get("Authorization")), []byte("Bearer "+activation)) == 1 {
			lock.Lock()
			for t, until := range tokens {
				if time.Now().After(until) {
					delete(tokens, t)
				}
			}
			token := secret()
			tokens[token] = time.Now().Add(time.Minute)
			lock.Unlock()
			json.NewEncoder(w).Encode(token)
			return
		}
		if r.Method == "GET" && strings.HasPrefix(r.URL.Path, "/open/") {
			token := strings.TrimPrefix(r.URL.Path, "/open/")
			lock.Lock()
			until, ok := tokens[token]
			delete(tokens, token)
			lock.Unlock()
			if ok && time.Now().Before(until) {
				http.SetCookie(w, &http.Cookie{Name: cookieName, Value: session, Path: "/", HttpOnly: true, SameSite: http.SameSiteStrictMode})
			}
			http.Redirect(w, r, "/", http.StatusSeeOther)
			return
		}
		c, err := r.Cookie(cookieName)
		if err != nil || subtle.ConstantTimeCompare([]byte(c.Value), []byte(session)) != 1 {
			http.Error(w, "앱을 실행할 때 표시된 주소로 열어 주세요.", 403)
			return
		}
		if o := r.Header.Get("Origin"); o != "" && o != "http://"+host {
			http.Error(w, "잘못된 요청 출처입니다.", 403)
			return
		}
		if s := r.Header.Get("Sec-Fetch-Site"); s == "cross-site" || s == "same-site" {
			http.Error(w, "외부 요청입니다.", 403)
			return
		}
		if r.Method != "GET" && r.Method != "HEAD" {
			ct, _, _ := mime.ParseMediaType(r.Header.Get("Content-Type"))
			if ct != "application/json" {
				http.Error(w, "JSON 요청이 필요합니다.", 415)
				return
			}
		}
		next.ServeHTTP(w, r)
	})
}
func main() {
	if err := run(); err != nil {
		log.Fatal(err)
	}
}
func run() error {
	config, err := os.UserConfigDir()
	if err != nil {
		return err
	}
	data := flag.String("data", filepath.Join(config, "Vibe"), "앱 데이터 디렉터리")
	port := flag.Int("port", 0, "로컬 포트 (0은 자동 선택)")
	noOpen := flag.Bool("no-open", false, "브라우저 자동 열기 끄기")
	flag.Parse()
	enrichPath()
	dir, err := filepath.Abs(*data)
	if err != nil {
		return err
	}
	if err = os.MkdirAll(dir, 0700); err != nil {
		return err
	}
	lock, err := lockInstance(filepath.Join(dir, "vibe.lock"))
	if err != nil {
		return reopen(dir, *noOpen, err)
	}
	defer lock.Close()
	store, err := workspace.New(dir)
	if err != nil {
		return err
	}
	agents, err := agent.New(dir)
	if err != nil {
		return err
	}
	builds := site.NewBuilder(dir)
	defer builds.Close()
	mux := http.NewServeMux()
	store.Register(mux)
	agents.Register(mux)
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	svc := service{ctx: ctx, data: dir, store: store, agents: agents, builds: builds}
	svc.register(mux)
	files, err := fs.Sub(webFiles, "web")
	if err != nil {
		return err
	}
	mux.Handle("GET /", http.FileServerFS(files))
	listener, err := net.Listen("tcp4", fmt.Sprintf("127.0.0.1:%d", *port))
	if err != nil {
		return err
	}
	defer listener.Close()
	// Different hostnames keep generated sites' cookies isolated from the management session.
	activation := secret()
	inst := instance{listener.Addr().(*net.TCPAddr).Port, activation}
	host := inst.host()
	token := secret()
	url := "http://" + host + "/open/" + token
	if err = saveJSON(filepath.Join(dir, "instance.json"), inst); err != nil {
		return err
	}
	defer os.Remove(filepath.Join(dir, "instance.json"))
	server := &http.Server{Handler: guarded(mux, host, token, secret(), activation), ReadHeaderTimeout: 5 * time.Second, IdleTimeout: 60 * time.Second, BaseContext: func(net.Listener) context.Context { return ctx }}
	go func() {
		<-ctx.Done()
		shutdown, cancel := context.WithTimeout(context.Background(), 3*time.Second)
		defer cancel()
		server.Shutdown(shutdown)
	}()
	launchBrowser(url, *noOpen)
	err = server.Serve(listener)
	if errors.Is(err, http.ErrServerClosed) {
		return nil
	}
	return err
}

type instance struct {
	Port int
	Key  string
}

func (i instance) host() string { return "vibe-" + i.Key[:20] + ".localhost:" + strconv.Itoa(i.Port) }
func reopen(dir string, noOpen bool, lockErr error) error {
	raw, err := os.ReadFile(filepath.Join(dir, "instance.json"))
	var inst instance
	if err != nil || json.Unmarshal(raw, &inst) != nil || len(inst.Key) != 64 || inst.Port < 1 || inst.Port > 65535 {
		return fmt.Errorf("앱 데이터 잠금: %w", lockErr)
	}
	base := "http://" + inst.host()
	req, err := http.NewRequest("POST", "http://127.0.0.1:"+strconv.Itoa(inst.Port)+"/activate", nil)
	if err != nil {
		return err
	}
	req.Host = inst.host()
	req.Header.Set("Authorization", "Bearer "+inst.Key)
	client := http.Client{Timeout: 3 * time.Second, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	resp, err := client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	var token string
	if resp.StatusCode != 200 || json.NewDecoder(resp.Body).Decode(&token) != nil || len(token) != 64 {
		return errors.New("실행 중인 Vibe에 연결할 수 없습니다")
	}
	launchBrowser(base+"/open/"+token, noOpen)
	return nil
}
func launchBrowser(url string, noOpen bool) {
	fmt.Println("Vibe 열기", url)
	if !noOpen {
		var cmd *exec.Cmd
		switch runtime.GOOS {
		case "darwin":
			cmd = exec.Command("open", url)
		case "windows":
			cmd = exec.Command("rundll32", "url.dll,FileProtocolHandler", url)
		default:
			cmd = exec.Command("xdg-open", url)
		}
		if err := cmd.Start(); err == nil {
			go cmd.Wait()
		} else {
			log.Printf("브라우저를 열 수 없습니다. 위 주소를 사용해 주세요.")
		}
	}
}
