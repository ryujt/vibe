package workspace

import (
	"encoding/json"
	"errors"
	"io"
	"net/http"
)

func respond(w http.ResponseWriter, status int, payload any, err error) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	if err != nil {
		switch {
		case errors.Is(err, errMissing):
			status = http.StatusNotFound
		case errors.Is(err, errInvalid):
			status = http.StatusBadRequest
		case errors.Is(err, errConflict), errors.Is(err, errLocation):
			status = http.StatusConflict
		default:
			status = http.StatusInternalServerError
		}
		payload = map[string]string{"error": err.Error()}
	}
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(payload)
}

func decode(w http.ResponseWriter, r *http.Request, target any, optional bool) error {
	decoder := json.NewDecoder(http.MaxBytesReader(w, r.Body, 6*maxDocument+4096))
	err := decoder.Decode(target)
	if optional && err == io.EOF {
		return nil
	}
	if err != nil || decoder.Decode(new(any)) != io.EOF {
		return errInvalid
	}
	return nil
}

func (s *Store) Register(mux *http.ServeMux) {
	mux.HandleFunc("GET /api/projects", func(w http.ResponseWriter, r *http.Request) {
		list, err := s.Projects()
		respond(w, 200, list, err)
	})
	mux.HandleFunc("POST /api/projects", func(w http.ResponseWriter, r *http.Request) {
		var req struct{ Name, Path string }
		if err := decode(w, r, &req, false); err != nil {
			respond(w, 400, nil, err)
			return
		}
		project, err := s.CreateProject(req.Name, req.Path)
		respond(w, 201, project, err)
	})
	mux.HandleFunc("POST /api/projects/{id}/reconnect", func(w http.ResponseWriter, r *http.Request) {
		var req struct{ Path string }
		if err := decode(w, r, &req, false); err != nil {
			respond(w, 400, nil, err)
			return
		}
		project, err := s.Reconnect(r.PathValue("id"), req.Path)
		respond(w, 200, project, err)
	})
	mux.HandleFunc("GET /api/projects/{id}/chats", func(w http.ResponseWriter, r *http.Request) {
		if _, err := s.ProjectPath(r.PathValue("id")); err != nil {
			respond(w, 0, nil, err)
			return
		}
		list, err := s.Chats(r.PathValue("id"))
		respond(w, 200, list, err)
	})
	mux.HandleFunc("POST /api/projects/{id}/chats", func(w http.ResponseWriter, r *http.Request) {
		var req struct{ Name string }
		if err := decode(w, r, &req, true); err != nil {
			respond(w, 400, nil, err)
			return
		}
		if _, err := s.ProjectPath(r.PathValue("id")); err != nil {
			respond(w, 0, nil, err)
			return
		}
		chat, err := s.CreateChat(r.PathValue("id"), req.Name)
		respond(w, 201, chat, err)
	})
	mux.HandleFunc("GET /api/projects/{id}/chats/{chat}/messages", func(w http.ResponseWriter, r *http.Request) {
		list, err := s.Messages(r.PathValue("id"), r.PathValue("chat"))
		respond(w, 200, list, err)
	})
	mux.HandleFunc("GET /api/projects/{id}/documents/{doc}", func(w http.ResponseWriter, r *http.Request) {
		doc, err := s.ReadDocument(r.PathValue("id"), r.PathValue("doc"))
		respond(w, 200, doc, err)
	})
	mux.HandleFunc("PUT /api/projects/{id}/documents/{doc}", func(w http.ResponseWriter, r *http.Request) {
		var req struct{ Content, Revision string }
		if err := decode(w, r, &req, false); err != nil {
			respond(w, 400, nil, err)
			return
		}
		doc, err := s.SaveDocument(r.PathValue("id"), r.PathValue("doc"), req.Content, req.Revision)
		respond(w, 200, doc, err)
	})
}
