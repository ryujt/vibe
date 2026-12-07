package main

import (
	"bufio"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"sync"
	"time"
)

// Events tell clients when to reread authoritative project state. No chat text or model output is logged.
type eventLog struct {
	mu       sync.Mutex
	projects map[string]*projectStream
}
type projectStream struct {
	seq     uint64
	changed chan struct{}
}
type projectEvent struct {
	Seq  uint64    `json:"seq"`
	Type string    `json:"type"`
	Job  string    `json:"job,omitempty"`
	Time time.Time `json:"time"`
}

func (s *service) eventsFile(id string) string { return filepath.Join(s.data, "events", id+".jsonl") }
func (s *service) streamLocked(id string) (*projectStream, error) {
	if s.events.projects == nil {
		s.events.projects = map[string]*projectStream{}
	}
	if stream := s.events.projects[id]; stream != nil {
		return stream, nil
	}
	stream := &projectStream{changed: make(chan struct{})}
	err := s.replay(id, 0, func(e projectEvent) error { stream.seq = e.Seq; return nil })
	if err != nil {
		return nil, err
	}
	s.events.projects[id] = stream
	return stream, nil
}
func (s *service) replay(id string, after uint64, accept func(projectEvent) error) error {
	f, err := os.Open(s.eventsFile(id))
	if errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	defer f.Close()
	scan := bufio.NewScanner(f)
	for scan.Scan() {
		var e projectEvent
		if json.Unmarshal(scan.Bytes(), &e) != nil {
			continue
		}
		if e.Seq > after {
			if err = accept(e); err != nil {
				return err
			}
		}
	}
	return scan.Err()
}
func (s *service) publish(id, kind, key string) {
	if id == "" || !validKey(id) {
		return
	}
	s.events.mu.Lock()
	defer s.events.mu.Unlock()
	stream, err := s.streamLocked(id)
	if err == nil {
		path := s.eventsFile(id)
		err = os.MkdirAll(filepath.Dir(path), 0700)
		if err == nil {
			var f *os.File
			f, err = os.OpenFile(path, os.O_APPEND|os.O_WRONLY|os.O_CREATE, 0600)
			if err == nil {
				err = json.NewEncoder(f).Encode(projectEvent{stream.seq + 1, kind, key, time.Now().UTC()})
				if err == nil {
					err = f.Sync()
				}
				f.Close()
			}
		}
		if err == nil {
			stream.seq++
			close(stream.changed)
			stream.changed = make(chan struct{})
			return
		}
	}
	slog.Warn("event record failed", "project", id, "error", err)
}
func (s *service) serveEvents(w http.ResponseWriter, r *http.Request) {
	id := r.PathValue("id")
	if _, err := s.store.ProjectPath(id); err != nil {
		http.NotFound(w, r)
		return
	}
	var cursor uint64
	if last := r.Header.Get("Last-Event-ID"); last != "" {
		var err error
		cursor, err = strconv.ParseUint(last, 10, 64)
		if err != nil {
			http.Error(w, "invalid cursor", 400)
			return
		}
	}
	flush, ok := w.(http.Flusher)
	if !ok {
		http.Error(w, "stream unavailable", 500)
		return
	}
	w.Header().Set("Content-Type", "text/event-stream")
	fmt.Fprint(w, ": connected\n\n")
	flush.Flush()
	ticker := time.NewTicker(15 * time.Second)
	defer ticker.Stop()
	for {
		s.events.mu.Lock()
		stream, err := s.streamLocked(id)
		if err != nil {
			s.events.mu.Unlock()
			return
		}
		changed, seq := stream.changed, stream.seq
		s.events.mu.Unlock()
		if seq > cursor {
			err = s.replay(id, cursor, func(e projectEvent) error {
				raw, _ := json.Marshal(e)
				_, err := fmt.Fprintf(w, "id: %d\nevent: project\ndata: %s\n\n", e.Seq, raw)
				cursor = e.Seq
				return err
			})
			if err != nil {
				return
			}
			flush.Flush()
		}
		select {
		case <-r.Context().Done():
			return
		case <-changed:
		case <-ticker.C:
			fmt.Fprint(w, ": ping\n\n")
			flush.Flush()
		}
	}
}
