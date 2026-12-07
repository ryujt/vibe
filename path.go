package main

import (
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
)

// Finder supplies a minimal PATH. Discover user-installed CLI binaries without sourcing shell startup scripts.
func enrichPath() {
	if runtime.GOOS != "darwin" {
		return
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return
	}
	dirs := filepath.SplitList(os.Getenv("PATH"))
	extras := []string{filepath.Join(home, ".local", "bin"), "/opt/homebrew/bin", "/usr/local/bin", filepath.Join(home, ".volta", "bin"), filepath.Join(home, ".bun", "bin")}
	versions, _ := filepath.Glob(filepath.Join(home, ".nvm", "versions", "node", "v*", "bin"))
	slices.Reverse(versions)
	for _, dir := range append(extras, versions...) {
		if _, err := os.Stat(dir); err == nil && !slices.Contains(dirs, dir) {
			dirs = append(dirs, dir)
		}
	}
	os.Setenv("PATH", strings.Join(dirs, string(os.PathListSeparator)))
}
