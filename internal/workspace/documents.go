package workspace

import (
	"crypto/sha256"
	"errors"
	"fmt"
	"io"
	"os"
	"strings"
	"unicode/utf8"
)

type Document struct {
	ID            string             `json:"id"`
	Name          string             `json:"name"`
	Content       string             `json:"content"`
	Revision      string             `json:"revision"`
	Draft         string             `json:"draft,omitempty"`
	DraftRevision string             `json:"draftRevision,omitempty"`
	History       []DocumentActivity `json:"history,omitempty"`
}

var documentNames = map[string]string{"requirements": "요구사항", "flow": "사용자 흐름", "system": "시스템 설계"}

const maxDocument = 8 << 20

type DocumentActivity struct {
	Input    string `json:"input"`
	Revision string `json:"revision"`
	Status   string `json:"status"`
}

type documentEdit struct {
	Input    string `json:"input,omitempty"`
	Document string `json:"document"`
	Before   string `json:"before"`
	After    string `json:"after"`
	Status   string `json:"status"`
	Draft    string `json:"draft,omitempty"`
}

func (s *Store) documentRoot(projectID, docID string) (*catalog, *projectRecord, *os.Root, error) {
	if _, ok := documentNames[docID]; !ok {
		return nil, nil, nil, errMissing
	}
	state, err := s.read()
	if err != nil {
		return nil, nil, nil, err
	}
	p, err := state.project(projectID)
	if err != nil {
		return nil, nil, nil, err
	}
	root, err := p.openRoot()
	return state, p, root, err
}

func revisionOf(content []byte) string { return fmt.Sprintf("%x", sha256.Sum256(content)) }

// Reconcile the intent with the actual file if the app stopped between the
// replacement and its acknowledgment. Retain the candidate on any divergence.
func (s *Store) resolveEdit(state *catalog, p *projectRecord, doc *Document) error {
	for i := len(p.Revisions) - 1; i >= 0; i-- {
		edit := &p.Revisions[i]
		if edit.Document != doc.ID {
			continue
		}
		if edit.Status == "pending" {
			if edit.After == doc.Revision {
				edit.Status = "saved"
				edit.Draft = ""
			} else {
				edit.Status = "conflict"
			}
			if err := s.write(state); err != nil {
				return err
			}
		}
		if edit.Status == "conflict" {
			doc.Draft = edit.Draft
			doc.DraftRevision = edit.Before
		}
		break
	}
	doc.History = p.documentHistory(doc.ID)
	return nil
}

func (p *projectRecord) documentHistory(id string) []DocumentActivity {
	var history []DocumentActivity
	for i := len(p.Revisions) - 1; i >= 0; i-- {
		e := p.Revisions[i]
		if e.Document == id && e.Input != "" {
			history = append(history, DocumentActivity{Input: e.Input, Revision: e.After, Status: e.Status})
		}
	}
	return history
}

func readBody(dir *os.Root, id string) (Document, os.FileMode, error) {
	doc := Document{ID: id, Name: documentNames[id], Revision: "missing"}
	name := id + ".md"
	info, err := dir.Lstat(name)
	if errors.Is(err, os.ErrNotExist) {
		return doc, 0600, nil
	}
	if err != nil {
		return Document{}, 0, err
	}
	if !info.Mode().IsRegular() {
		return Document{}, 0, errors.New("문서 위치에 일반 파일이 필요합니다")
	}
	file, err := dir.Open(name)
	if err != nil {
		return Document{}, 0, err
	}
	defer file.Close()
	b, err := io.ReadAll(io.LimitReader(file, maxDocument+1))
	if err != nil {
		return Document{}, 0, err
	}
	if len(b) > maxDocument || !utf8.Valid(b) {
		return Document{}, 0, fmt.Errorf("%w: UTF-8 문서와 크기 제한을 확인해 주세요", errInvalid)
	}
	doc.Content = string(b)
	doc.Revision = revisionOf(b)
	return doc, info.Mode().Perm(), nil
}

func (s *Store) ReadDocument(projectID, docID string) (Document, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, p, root, err := s.documentRoot(projectID, docID)
	if err != nil {
		return Document{}, err
	}
	defer root.Close()
	dir, err := root.OpenRoot("docs")
	if errors.Is(err, os.ErrNotExist) {
		if _, e := root.Lstat("docs"); !errors.Is(e, os.ErrNotExist) {
			return Document{}, err
		}
		doc := Document{ID: docID, Name: documentNames[docID], Revision: "missing"}
		err = s.resolveEdit(state, p, &doc)
		return doc, err
	}
	if err != nil {
		return Document{}, err
	}
	defer dir.Close()
	doc, _, err := readBody(dir, docID)
	if err == nil {
		err = s.resolveEdit(state, p, &doc)
	}
	return doc, err
}

func (s *Store) SaveDocument(projectID, docID, content, revision string) (Document, error) {
	return s.SaveDocumentEdit(projectID, docID, content, revision, "")
}

func (s *Store) SaveDocumentEdit(projectID, docID, content, revision, input string) (Document, error) {
	if strings.TrimSpace(content) == "" || len(content) > maxDocument || !utf8.ValidString(content) || revision == "" {
		return Document{}, errInvalid
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	state, p, root, err := s.documentRoot(projectID, docID)
	if err != nil {
		return Document{}, err
	}
	defer root.Close()
	dir, err := root.OpenRoot("docs")
	if errors.Is(err, os.ErrNotExist) {
		if revision != "missing" {
			return Document{}, s.recordConflict(state, p, docID, content, revision, input)
		}
		if err = root.Mkdir("docs", 0755); err != nil && !errors.Is(err, os.ErrExist) {
			return Document{}, err
		}
		dir, err = root.OpenRoot("docs")
	}
	if err != nil {
		return Document{}, err
	}
	defer dir.Close()
	current, mode, err := readBody(dir, docID)
	if err != nil {
		return Document{}, err
	}
	if err = s.resolveEdit(state, p, &current); err != nil {
		return Document{}, err
	}
	if current.Revision != revision {
		return Document{}, s.recordConflict(state, p, docID, content, revision, input)
	}
	if current.Content == content {
		if input != "" {
			p.Revisions = append(p.Revisions, documentEdit{Input: input, Document: docID, Before: revision, After: revision, Status: "unchanged"})
			if err = s.write(state); err != nil {
				return Document{}, err
			}
			current.History = p.documentHistory(docID)
		}
		return current, nil
	}
	check := func() error {
		latest, _, e := readBody(dir, docID)
		if e != nil {
			return e
		}
		if latest.Revision != revision {
			return errConflict
		}
		return nil
	}
	edit := documentEdit{Input: input, Document: docID, Before: revision, After: revisionOf([]byte(content)), Status: "pending", Draft: content}
	p.Revisions = append(p.Revisions, edit)
	if err = s.write(state); err != nil {
		return Document{}, err
	}
	if err = replace(dir, docID+".md", []byte(content), mode, revision == "missing", check); err != nil {
		// The durable pending entry keeps the candidate recoverable on the next read.
		return Document{}, err
	}
	entry := &p.Revisions[len(p.Revisions)-1]
	entry.Status = "saved"
	entry.Draft = ""
	current.Content = content
	current.Revision = entry.After
	current.Draft, current.DraftRevision = "", ""
	current.History = p.documentHistory(docID)
	return current, s.write(state)
}

func (s *Store) recordConflict(state *catalog, p *projectRecord, id, content, revision, input string) error {
	p.Revisions = append(p.Revisions, documentEdit{Input: input, Document: id, Before: revision, After: revisionOf([]byte(content)), Status: "conflict", Draft: content})
	if err := s.write(state); err != nil {
		return err
	}
	return errConflict
}
