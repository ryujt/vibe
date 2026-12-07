//go:build unix

package workspace

import (
	"fmt"
	"os"
	"syscall"
)

func folderIdentity(dir *os.File) (string, error) {
	info, err := dir.Stat()
	if err != nil {
		return "", err
	}
	st := info.Sys().(*syscall.Stat_t)
	return fmt.Sprintf("%x:%x", uint64(st.Dev), uint64(st.Ino)), nil
}
