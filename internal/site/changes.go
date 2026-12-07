package site

import (
	"bytes"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
)

func randomID() string { var b [16]byte; rand.Read(b[:]); return hex.EncodeToString(b[:]) }

type Change struct {
	Path    string `json:"path"`
	Content string `json:"content"`
}
type entry struct {
	Path          string
	Before, After []byte
	Existed       bool
}
type journal struct {
	ProjectPath, Chat, Request string
	Entries                    []entry
}

// Recover rolls back only files still matching the interrupted operation's output.
type Committed func(chat, request string) (bool, error)

func Recover(data, id, dir string, committed Committed) error {
	name := filepath.Join(data, "transactions", id+".json")
	b, err := os.ReadFile(name)
	if os.IsNotExist(err) {
		return nil
	}
	if err != nil {
		return err
	}
	var j journal
	if err = json.Unmarshal(b, &j); err != nil {
		return err
	}
	if committed != nil {
		done, err := committed(j.Chat, j.Request)
		if err != nil {
			return err
		}
		if done {
			return os.Remove(name)
		}
	}
	if j.ProjectPath != dir {
		return errors.New("프로젝트 경로가 바뀌어 파일 복구를 보류했습니다")
	}
	root, err := os.OpenRoot(dir)
	if err != nil {
		return err
	}
	defer root.Close()
	for _, e := range j.Entries {
		content, err := root.ReadFile(e.Path)
		if os.IsNotExist(err) && !e.Existed {
			continue
		}
		if err != nil {
			return err
		}
		if e.Existed && bytes.Equal(content, e.Before) {
			continue
		}
		if !bytes.Equal(content, e.After) {
			return fmt.Errorf("외부 수정으로 복구를 보류했습니다: %s", e.Path)
		}
		if e.Existed {
			err = atomic(root, e.Path, e.Before)
		} else {
			err = root.Remove(e.Path)
		}
		if err != nil {
			return err
		}
	}
	return os.Remove(name)
}
func Apply(data, id, dir, chat, request string, base Snapshot, changes []Change, commit func() error) error {
	if len(changes) == 0 {
		return commit()
	}
	if len(changes) > 24 {
		return errors.New("한 번에 수정할 수 있는 파일 수를 넘었습니다")
	}
	root, err := os.OpenRoot(dir)
	if err != nil {
		return err
	}
	defer root.Close()
	j := journal{ProjectPath: dir, Chat: chat, Request: request}
	seen := map[string]bool{}
	for _, c := range changes {
		if !Editable(c.Path) || len(c.Content) > MaxText || seen[c.Path] {
			return errors.New("파일 경로, 중복 또는 크기 제한을 확인해 주세요")
		}
		seen[c.Path] = true
		before, exists := base[c.Path]
		j.Entries = append(j.Entries, entry{c.Path, before, []byte(c.Content), exists})
	}
	current, err := Read(dir)
	if err != nil {
		return err
	}
	if base.Digest() != current.Digest() {
		return errors.New("응답 작성 중 프로젝트 파일이 변경되었습니다. 다시 요청해 주세요")
	}
	for _, e := range j.Entries {
		for parent := filepath.Dir(e.Path); parent != "."; parent = filepath.Dir(parent) {
			info, err := root.Lstat(parent)
			if err == nil && !info.IsDir() {
				return fmt.Errorf("웹 파일 상위 경로가 실제 폴더가 아닙니다: %s", parent)
			}
			if err != nil && !os.IsNotExist(err) {
				return err
			}
		}
		info, err := root.Lstat(e.Path)
		if err == nil && (!e.Existed || !info.Mode().IsRegular()) {
			return fmt.Errorf("파일 경로 충돌: %s", e.Path)
		}
		if err != nil && !os.IsNotExist(err) {
			return err
		}
	}
	txnDir := filepath.Join(data, "transactions")
	if err = os.MkdirAll(txnDir, 0700); err != nil {
		return err
	}
	txRoot, err := os.OpenRoot(txnDir)
	if err != nil {
		return err
	}
	defer txRoot.Close()
	raw, err := json.Marshal(j)
	if err != nil {
		return err
	}
	if err = atomic(txRoot, id+".json", raw); err != nil {
		return err
	}
	for _, e := range j.Entries {
		if err = atomic(root, e.Path, e.After); err != nil {
			return errors.Join(err, Recover(data, id, dir, nil))
		}
	}
	if err = commit(); err != nil {
		return errors.Join(err, Recover(data, id, dir, nil))
	}
	return txRoot.Remove(id + ".json")
}
