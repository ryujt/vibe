package agent

import (
	"bytes"
	"context"
	"fmt"
	"os/exec"
	"strings"
	"time"
)

type limitedBuffer struct {
	data     bytes.Buffer
	max      int
	overflow bool
}

func (b *limitedBuffer) Write(p []byte) (int, error) {
	n := len(p)
	if n > b.max-b.data.Len() {
		p = p[:b.max-b.data.Len()]
		b.overflow = true
	}
	_, err := b.data.Write(p)
	return n, err
}

func invoke(ctx context.Context, path, dir, input string, env, args []string) (string, error) {
	cmd := exec.CommandContext(ctx, path, args...)
	cmd.Dir = dir
	cmd.Env = env
	cmd.Stdin = strings.NewReader(input)
	cmd.WaitDelay = time.Second
	controlProcess(cmd)
	out := &limitedBuffer{max: 8 << 20}
	cmd.Stdout = out
	// CLI stderr can contain credentials or the entire user prompt.
	if err := cmd.Run(); err != nil {
		if ctx.Err() != nil {
			return "", ctx.Err()
		}
		return "", fmt.Errorf("CLI 실행 실패 (%w). CLI 인증 및 사용 한도를 확인해 주세요", err)
	}
	if out.overflow {
		return "", fmt.Errorf("CLI 응답 크기 한도를 초과했습니다")
	}
	return out.data.String(), nil
}
