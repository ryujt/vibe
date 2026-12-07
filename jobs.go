package main

import (
	"context"
	"encoding/json"
	"errors"
	"io/fs"
	"net/http"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"time"
)

type job struct {
	ID      string    `json:"id"`
	Chat    string    `json:"chat"`
	Input   string    `json:"input"`
	Status  string    `json:"status"`
	Error   string    `json:"error,omitempty"`
	Updated time.Time `json:"updated"`
}
type jobTracker struct {
	mu     sync.Mutex
	active map[string]context.CancelFunc
}

func jobKey(id, chat, request string) string { return id + "/" + chat + "/" + request }
func validKey(s string) bool {
	if len(s) == 0 || len(s) > 128 {
		return false
	}
	for _, r := range s {
		if !(r >= '0' && r <= '9' || r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z' || r == '_' || r == '-') {
			return false
		}
	}
	return true
}
func saveJSON(path string, value any) error {
	if err := os.MkdirAll(filepath.Dir(path), 0700); err != nil {
		return err
	}
	f, err := os.CreateTemp(filepath.Dir(path), ".pending-")
	if err != nil {
		return err
	}
	defer os.Remove(f.Name())
	err = json.NewEncoder(f).Encode(value)
	if err == nil {
		err = f.Sync()
	}
	closeErr := f.Close()
	if err != nil {
		return err
	}
	if closeErr != nil {
		return closeErr
	}
	return os.Rename(f.Name(), path)
}
func (s *service) jobPath(id, chat, key string) string {
	return filepath.Join(s.data, "jobs", id, chat, key+".json")
}
func (s *service) startJob(id, chat, input, key string) (context.Context, func(error) error, error) {
	j := job{ID: key, Chat: chat, Input: input, Status: "running", Updated: time.Now().UTC()}
	path := s.jobPath(id, chat, key)
	tracker := &s.jobs
	tracker.mu.Lock()
	defer tracker.mu.Unlock()
	if raw, err := os.ReadFile(path); err == nil {
		var old job
		if err = json.Unmarshal(raw, &old); err != nil {
			return nil, nil, err
		}
		if old.Input != input {
			return nil, nil, problem(409, "같은 요청 ID의 입력이 다릅니다.")
		}
	} else if !errors.Is(err, fs.ErrNotExist) {
		return nil, nil, err
	}
	if err := saveJSON(path, j); err != nil {
		return nil, nil, err
	}
	parent := s.ctx
	if parent == nil {
		parent = context.Background()
	}
	ctx, cancel := context.WithTimeout(parent, 5*time.Minute)
	k := jobKey(id, chat, key)
	if tracker.active == nil {
		tracker.active = map[string]context.CancelFunc{}
	}
	tracker.active[k] = cancel
	finish := func(outcome error) error {
		tracker.mu.Lock()
		defer tracker.mu.Unlock()
		delete(tracker.active, k)
		defer cancel()
		j.Status = "completed"
		if outcome != nil {
			j.Error = outcome.Error()
			j.Status = "failed"
			if errors.Is(outcome, context.Canceled) {
				j.Status = "cancelled"
			}
		}
		j.Updated = time.Now().UTC()
		err := saveJSON(path, j)
		if err == nil {
			s.publish(id, "turn."+j.Status, key)
		}
		return err
	}
	s.publish(id, "turn.started", key)
	return ctx, finish, nil
}
func (s *service) listJobs(id, chat string) ([]job, error) {
	if _, err := s.store.Messages(id, chat); err != nil {
		return nil, err
	}
	dir := filepath.Dir(s.jobPath(id, chat, "x"))
	s.jobs.mu.Lock()
	defer s.jobs.mu.Unlock()
	files, err := os.ReadDir(dir)
	jobs := []job{}
	if errors.Is(err, fs.ErrNotExist) {
		return jobs, nil
	}
	if err != nil {
		return nil, err
	}
	for _, f := range files {
		if !strings.HasSuffix(f.Name(), ".json") {
			continue
		}
		raw, err := os.ReadFile(filepath.Join(dir, f.Name()))
		if err != nil {
			return nil, err
		}
		var j job
		if err = json.Unmarshal(raw, &j); err != nil {
			return nil, err
		}
		if j.Status == "running" && s.jobs.active[jobKey(id, chat, j.ID)] == nil {
			_, _, found, err := s.store.TurnResult(id, chat, j.ID)
			if err != nil {
				return nil, err
			}
			if found {
				j.Status = "completed"
			} else {
				j.Status = "interrupted"
				j.Error = "앱 종료로 작업이 중단되었습니다. 입력을 확인하고 다시 시도해 주세요."
			}
			if err = saveJSON(filepath.Join(dir, f.Name()), j); err != nil {
				return nil, err
			}
		}
		jobs = append(jobs, j)
	}
	sort.Slice(jobs, func(i, j int) bool { return jobs[i].Updated.After(jobs[j].Updated) })
	return jobs, nil
}
func (s *service) jobRoutes(m *http.ServeMux) {
	m.HandleFunc("GET /api/projects/{id}/chats/{chat}/jobs", send(func(w http.ResponseWriter, r *http.Request) (any, error) {
		return s.listJobs(r.PathValue("id"), r.PathValue("chat"))
	}))
	m.HandleFunc("POST /api/projects/{id}/chats/{chat}/jobs/{key}/cancel", send(func(w http.ResponseWriter, r *http.Request) (any, error) {
		id, chat, key := r.PathValue("id"), r.PathValue("chat"), r.PathValue("key")
		if !validKey(key) {
			return nil, problem(400, "요청 ID가 올바르지 않습니다.")
		}
		s.jobs.mu.Lock()
		defer s.jobs.mu.Unlock()
		if cancel := s.jobs.active[jobKey(id, chat, key)]; cancel != nil {
			cancel()
			return map[string]bool{"cancelled": true}, nil
		}
		return nil, problem(409, "이미 끝났거나 취소할 수 없는 작업입니다.")
	}))
}
