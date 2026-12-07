package site

import (
	"archive/tar"
	"bufio"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"time"
)

// Official SHA256SUMS for the two macOS archives in this release.
// Only the node executable is extracted and it is installed in Vibe's private tools folder.
const nodeVersion = "24.23.0"

var nodeHashes = map[string]string{"arm64": "fceeebf57c1f4f18aa6aa92114e60e3a55fa8a31210fffac52a2886b24a957c6", "amd64": "fea7684ed898b204119a840a8283e7062eb61c5a185c1965996d2ebfc36ef666"}

func installSupported() bool { return runtime.GOOS == "darwin" && nodeHashes[runtime.GOARCH] != "" }
func archiveName() string {
	arch := runtime.GOARCH
	if arch == "amd64" {
		arch = "x64"
	}
	return "node-v" + nodeVersion + "-darwin-" + arch
}
func nodeURL() string {
	return "https://nodejs.org/dist/v" + nodeVersion + "/" + archiveName() + ".tar.gz"
}
func (b *Builder) node(ctx context.Context) (string, string) {
	system, _ := exec.LookPath("node")
	for _, p := range []string{filepath.Join(b.data, "tools", nodeVersion, "node"), system} {
		if p == "" {
			continue
		}
		probe, cancel := context.WithTimeout(ctx, 3*time.Second)
		cmd := exec.CommandContext(probe, p, "--version")
		cmd.Env = []string{"LANG=C"}
		v, err := cmd.Output()
		cancel()
		if err != nil {
			continue
		}
		version := strings.TrimSpace(string(v))
		major, _, _ := strings.Cut(strings.TrimPrefix(version, "v"), ".")
		n, _ := strconv.Atoi(major)
		if n >= 22 {
			return p, version
		}
	}
	return "", ""
}
func (b *Builder) install(ctx context.Context) error {
	if !installSupported() {
		return errors.New("이 운영체제에는 검증된 자동 설치 패키지가 없습니다")
	}
	dir := filepath.Join(b.data, "tools", nodeVersion)
	if err := os.MkdirAll(dir, 0700); err != nil {
		return err
	}
	temp, err := os.CreateTemp(dir, ".download-")
	if err != nil {
		return err
	}
	defer os.Remove(temp.Name())
	defer temp.Close()
	req, err := http.NewRequestWithContext(ctx, "GET", nodeURL(), nil)
	if err != nil {
		return err
	}
	client := http.Client{Timeout: 3 * time.Minute}
	resp, err := client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode != 200 {
		return fmt.Errorf("Node.js 다운로드 실패 (%d)", resp.StatusCode)
	}
	sum := sha256.New()
	if _, err = io.Copy(io.MultiWriter(temp, sum), io.LimitReader(resp.Body, 128<<20)); err != nil {
		return err
	}
	if hex.EncodeToString(sum.Sum(nil)) != nodeHashes[runtime.GOARCH] {
		return errors.New("Node.js 패키지 검증에 실패했습니다")
	}
	if _, err = temp.Seek(0, 0); err != nil {
		return err
	}
	gz, err := gzip.NewReader(bufio.NewReader(temp))
	if err != nil {
		return err
	}
	defer gz.Close()
	tarReader := tar.NewReader(gz)
	for {
		h, err := tarReader.Next()
		if err != nil {
			return err
		}
		if h.Name != archiveName()+"/bin/node" {
			continue
		}
		if h.Typeflag != tar.TypeReg || h.Size <= 0 || h.Size > 256<<20 {
			return errors.New("Node.js 실행 파일 형식 오류")
		}
		binary, err := os.CreateTemp(dir, ".node-")
		if err != nil {
			return err
		}
		defer os.Remove(binary.Name())
		_, err = io.CopyN(binary, tarReader, h.Size)
		if err == nil {
			err = binary.Chmod(0700)
		}
		if err == nil {
			err = binary.Sync()
		}
		closeErr := binary.Close()
		if err != nil {
			return err
		}
		if closeErr != nil {
			return closeErr
		}
		return os.Rename(binary.Name(), filepath.Join(dir, "node"))
	}
}
