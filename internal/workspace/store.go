// Package workspace persists project registrations, conversations and project documents.
package workspace

import (
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
)

type Project struct {
	ID   string `json:"id"`
	Name string `json:"name"`
	Path string `json:"path"`
}

type Chat struct {
	ID   string `json:"id"`
	Name string `json:"name"`
}

type Message struct {
	Role    string `json:"role"`
	Content string `json:"content"`
}

type projectRecord struct {
	Project
	Identity  string                     `json:"identity,omitempty"`
	Revisions []documentEdit             `json:"revisions,omitempty"`
	Turns     map[string]map[string]turn `json:"turns,omitempty"`
	Chats     []Chat                     `json:"chats"`
	Messages  map[string][]Message       `json:"messages"`
}

type catalog struct {
	Root     string          `json:"root"`
	Projects []projectRecord `json:"projects"`
}

type Store struct {
	mu  sync.Mutex
	dir string
}

var (
	errMissing  = errors.New("항목을 찾을 수 없습니다")
	errInvalid  = errors.New("입력을 확인해 주세요")
	errLocation = errors.New("프로젝트 폴더 위치와 접근 권한을 확인해 주세요")
	errConflict = errors.New("문서가 변경되었습니다. 최신 내용을 다시 확인해 주세요")
)

func uuid() string {
	var b [16]byte
	rand.Read(b[:])
	b[6] = b[6]&15 | 64
	b[8] = b[8]&63 | 128
	return fmt.Sprintf("%x-%x-%x-%x-%x", b[:4], b[4:6], b[6:8], b[8:10], b[10:])
}

func New(dataDir string) (*Store, error) {
	if dataDir == "" {
		return nil, errInvalid
	}
	if err := os.MkdirAll(dataDir, 0700); err != nil {
		return nil, err
	}
	s := &Store{dir: dataDir}
	state, err := s.read()
	if errors.Is(err, os.ErrNotExist) {
		home, e := os.UserHomeDir()
		if e != nil {
			return nil, e
		}
		err = s.write(&catalog{Root: filepath.Join(home, "Documents", "Vibe", "Projects")})
	} else if err == nil {
		changed := false
		for i := range state.Projects {
			p := &state.Projects[i]
			if p.Identity == "" {
				// Older registrations have only the original absolute directory name.
				// Bind that location once when it can still be resolved.
				if path, e := directory(p.Path); e == nil {
					if identity, e := identityAt(path); e == nil {
						p.Path, p.Identity = path, identity
						changed = true
					}
				}
			}
			if len(p.Chats) == 0 && len(p.Messages) == 0 {
				p.Chats = []Chat{{ID: uuid(), Name: "새 채팅"}}
				changed = true
			}
		}
		if changed {
			err = s.write(state)
		}
	}
	if err != nil {
		return nil, err
	}
	return s, nil
}

func (s *Store) read() (*catalog, error) {
	b, err := os.ReadFile(filepath.Join(s.dir, "workspace.json"))
	if err != nil {
		return nil, err
	}
	var state catalog
	if err := json.Unmarshal(b, &state); err != nil {
		return nil, err
	}
	if !filepath.IsAbs(state.Root) {
		return nil, errors.New("저장 루트 설정을 읽을 수 없습니다")
	}
	return &state, nil
}

func (s *Store) write(state *catalog) error {
	b, err := json.Marshal(state)
	if err != nil {
		return err
	}
	root, err := os.OpenRoot(s.dir)
	if err != nil {
		return err
	}
	defer root.Close()
	return replace(root, "workspace.json", b, 0600, false, nil)
}

// replace stages, flushes and closes the candidate before validating and renaming it.
func replace(root *os.Root, name string, b []byte, mode os.FileMode, create bool, validate func() error) error {
	tmp := ".vibe-" + uuid() + ".tmp"
	f, err := root.OpenFile(tmp, os.O_WRONLY|os.O_CREATE|os.O_EXCL, mode)
	if err != nil {
		return err
	}
	defer root.Remove(tmp)
	_, err = f.Write(b)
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
	if validate != nil {
		if err = validate(); err != nil {
			return err
		}
	}
	if create {
		err = root.Link(tmp, name)
		if errors.Is(err, os.ErrExist) {
			return errConflict
		}
		return err
	}
	return root.Rename(tmp, name)
}

func (s *Store) Root() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, e := s.read()
	if e != nil {
		return ""
	}
	return state.Root
}

func absolute(path string) (string, error) {
	path = strings.TrimSpace(path)
	if path == "~" || strings.HasPrefix(path, "~/") {
		home, err := os.UserHomeDir()
		if err != nil {
			return "", err
		}
		path = filepath.Join(home, strings.TrimPrefix(strings.TrimPrefix(path, "~"), "/"))
	}
	if !filepath.IsAbs(path) {
		return "", fmt.Errorf("%w: 절대 경로를 입력해 주세요", errInvalid)
	}
	return filepath.Clean(path), nil
}

func directory(path string) (string, error) {
	path, err := absolute(path)
	if err != nil {
		return "", err
	}
	path, err = filepath.EvalSymlinks(path)
	if err != nil {
		return "", fmt.Errorf("%w: %v", errLocation, err)
	}
	info, err := os.Stat(path)
	if err != nil || !info.IsDir() {
		return "", errLocation
	}
	return path, nil
}

func (s *Store) SetRoot(path string) error {
	path, err := absolute(path)
	if err != nil {
		return err
	}
	if err = os.MkdirAll(path, 0700); err != nil {
		return err
	}
	path, err = directory(path)
	if err != nil {
		return err
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return err
	}
	state.Root = path
	return s.write(state)
}

func (c *catalog) project(id string) (*projectRecord, error) {
	for i := range c.Projects {
		if c.Projects[i].ID == id {
			return &c.Projects[i], nil
		}
	}
	return nil, errMissing
}

func (s *Store) Projects() ([]Project, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return nil, err
	}
	out := make([]Project, 0, len(state.Projects))
	for _, p := range state.Projects {
		out = append(out, p.Project)
	}
	return out, nil
}

func identityAt(path string) (string, error) {
	dir, err := os.Open(path)
	if err != nil {
		return "", err
	}
	defer dir.Close()
	return folderIdentity(dir)
}

func (s *Store) CreateProject(name, path string) (created Project, err error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return Project{}, err
	}
	name = strings.TrimSpace(name)
	id := uuid()
	newFolder := path == ""
	if newFolder {
		if name == "" {
			return Project{}, errInvalid
		}
		if err = os.MkdirAll(state.Root, 0700); err != nil {
			return Project{}, err
		}
		root, e := directory(state.Root)
		if e != nil {
			return Project{}, e
		}
		path = filepath.Join(root, id)
		if err = os.Mkdir(path, 0700); err != nil {
			return Project{}, err
		}
		defer func() {
			if err != nil {
				_ = os.Remove(path)
			}
		}() // Only a still-empty folder can be removed.
	} else {
		path, err = directory(path)
		if err != nil {
			return Project{}, err
		}
		if name == "" {
			name = filepath.Base(path)
		}
	}
	identity, err := identityAt(path)
	if err != nil {
		return Project{}, err
	}
	for _, p := range state.Projects {
		if p.Path == path && p.Identity != identity {
			return Project{}, errLocation
		}
	}
	for i := range state.Projects {
		p := &state.Projects[i]
		if p.Identity == identity {
			if p.Path != path {
				p.Path = path
				if err = s.write(state); err != nil {
					return Project{}, err
				}
			}
			return p.Project, nil
		}
	}
	p := Project{ID: id, Name: name, Path: path}
	state.Projects = append(state.Projects, projectRecord{Project: p, Identity: identity, Chats: []Chat{{ID: uuid(), Name: "새 채팅"}}})
	return p, s.write(state)
}

// Reconnect changes the registration path only after the selected folder's identity matches.
func (s *Store) Reconnect(id, path string) (Project, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return Project{}, err
	}
	p, err := state.project(id)
	if err != nil {
		return Project{}, err
	}
	path, err = directory(path)
	if err != nil {
		return Project{}, err
	}
	identity, err := identityAt(path)
	if err != nil {
		return Project{}, err
	}
	if p.Identity == "" || p.Identity != identity {
		return Project{}, errLocation
	}
	for _, other := range state.Projects {
		if other.ID != id && other.Path == path {
			return Project{}, errLocation
		}
	}
	p.Path = path
	if err = s.write(state); err != nil {
		return Project{}, err
	}
	return p.Project, nil
}

func (s *Store) ProjectPath(id string) (string, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return "", err
	}
	p, err := state.project(id)
	if err != nil {
		return "", err
	}
	root, err := p.openRoot()
	if err != nil {
		return "", err
	}
	root.Close()
	return p.Path, nil
}

// openRoot binds all subsequent document operations to the checked directory.
func (p *projectRecord) openRoot() (*os.Root, error) {
	root, err := os.OpenRoot(p.Path)
	if err != nil {
		return nil, fmt.Errorf("%w: %v", errLocation, err)
	}
	f, err := root.Open(".")
	if err != nil {
		root.Close()
		return nil, err
	}
	identity, err := folderIdentity(f)
	f.Close()
	if err != nil || p.Identity == "" || identity != p.Identity {
		root.Close()
		return nil, errLocation
	}
	return root, nil
}

func (s *Store) Chats(projectID string) ([]Chat, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return nil, err
	}
	p, err := state.project(projectID)
	if err != nil {
		return nil, err
	}
	return append([]Chat{}, p.Chats...), nil
}

func (s *Store) CreateChat(projectID, name string) (Chat, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return Chat{}, err
	}
	p, err := state.project(projectID)
	if err != nil {
		return Chat{}, err
	}
	name = strings.TrimSpace(name)
	if name == "" {
		name = "새 채팅"
	}
	chat := Chat{ID: uuid(), Name: name}
	p.Chats = append([]Chat{chat}, p.Chats...)
	return chat, s.write(state)
}

func (c *catalog) conversation(projectID, chatID string) (*projectRecord, error) {
	p, err := c.project(projectID)
	if err != nil {
		return nil, err
	}
	if !slices.ContainsFunc(p.Chats, func(chat Chat) bool { return chat.ID == chatID }) {
		return nil, errMissing
	}
	return p, nil
}

func (s *Store) Messages(projectID, chatID string) ([]Message, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return nil, err
	}
	p, err := state.conversation(projectID, chatID)
	if err != nil {
		return nil, err
	}
	return append([]Message{}, p.Messages[chatID]...), nil
}

func (s *Store) AppendMessage(projectID, chatID, role, content string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return err
	}
	p, err := state.conversation(projectID, chatID)
	if err != nil {
		return err
	}
	if role == "" || strings.TrimSpace(content) == "" {
		return errInvalid
	}
	p.appendMessage(chatID, role, content)
	return s.write(state)
}

func (p *projectRecord) appendMessage(chatID, role, content string) {
	if p.Messages == nil {
		p.Messages = make(map[string][]Message)
	}
	if len(p.Messages[chatID]) == 0 && role == "user" {
		title := []rune(strings.Join(strings.Fields(content), " "))
		for i := range p.Chats {
			if p.Chats[i].ID == chatID && p.Chats[i].Name == "새 채팅" {
				p.Chats[i].Name = string(title[:min(40, len(title))])
			}
		}
	}
	p.Messages[chatID] = append(p.Messages[chatID], Message{Role: role, Content: content})
}
