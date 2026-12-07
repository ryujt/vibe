package agent

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

type Agent struct {
	ID        string `json:"id"`
	Name      string `json:"name"`
	Installed bool   `json:"installed"`
	Ready     bool   `json:"ready"`
	Selected  bool   `json:"selected"`
	Status    string `json:"status"`
	Reason    string `json:"reason"`
}

type profile struct {
	id, name           string
	helpArgs, required []string
}

var profiles = []profile{
	{"claude", "Claude Code", []string{"--help"}, []string{"--tools", "--safe-mode", "--strict-mcp-config", "--no-session-persistence"}},
	{"codex", "Codex CLI", []string{"exec", "--help"}, []string{"--ignore-user-config", "--ephemeral", "--sandbox", "--json", "--disable"}},
	{"gemini", "Gemini CLI", []string{"--help"}, []string{"--admin-policy", "--approval-mode", "--allowed-mcp-server-names", "--output-format"}},
}

// Ask and the setup probe must agree on every disabled capability.
var codexRestrictedFeatures = []string{"shell_tool", "unified_exec", "apps", "plugins", "hooks", "multi_agent", "image_generation", "computer_use", "view_image", "goals"}

func codexRestrictions() []string {
	var args []string
	for _, feature := range codexRestrictedFeatures {
		args = append(args, "--disable", feature)
	}
	return args
}

func geminiHome() string {
	home := os.Getenv("GEMINI_CLI_HOME")
	if home == "" {
		home, _ = os.UserHomeDir()
	}
	return filepath.Join(home, ".gemini")
}

func geminiAuth() string {
	var settings struct {
		Security struct{ Auth struct{ SelectedType string } }
	}
	b, _ := os.ReadFile(filepath.Join(geminiHome(), "settings.json"))
	_ = json.Unmarshal(b, &settings)
	switch settings.Security.Auth.SelectedType {
	case "oauth-personal":
		if info, err := os.Stat(filepath.Join(geminiHome(), "oauth_creds.json")); err == nil && info.Size() > 0 {
			return "oauth-personal"
		}
	case "vertex-ai":
		if os.Getenv("GOOGLE_CLOUD_PROJECT") != "" || os.Getenv("GOOGLE_API_KEY") != "" {
			return "vertex-ai"
		}
	}
	if os.Getenv("GEMINI_API_KEY") != "" {
		return "gemini-api-key"
	}
	return ""
}

func probe(ctx context.Context, p profile, dir string) Agent {
	a := Agent{ID: p.id, Name: p.name, Status: "missing", Reason: "CLI를 설치한 뒤 다시 확인해 주세요"}
	path, err := exec.LookPath(p.id)
	if err != nil {
		return a
	}
	a.Installed = true
	ctx, cancel := context.WithTimeout(ctx, 8*time.Second)
	defer cancel()
	help, err := invoke(ctx, path, dir, "", nil, p.helpArgs)
	a.Status = "incompatible"
	a.Reason = "제한 실행을 지원하는 CLI 버전이 필요합니다"
	if err != nil {
		return a
	}
	for _, flag := range p.required {
		if !strings.Contains(help, flag) {
			return a
		}
	}
	auth := false
	switch p.id {
	case "codex":
		if _, err := invoke(ctx, path, dir, "", nil, append(codexRestrictions(), "features", "list")); err != nil {
			return a
		}
		// Codex reports status on stderr; its exit code is the authentication contract.
		_, err = invoke(ctx, path, dir, "", nil, []string{"login", "status"})
		auth = err == nil
	case "claude":
		status, err := invoke(ctx, path, dir, "", nil, []string{"auth", "status", "--json"})
		var info struct{ LoggedIn bool }
		auth = err == nil && json.Unmarshal([]byte(status), &info) == nil && info.LoggedIn
	case "gemini":
		auth = geminiAuth() != ""
	}
	if !auth {
		a.Status = "auth_required"
		a.Reason = "CLI에서 로그인하거나 API 키를 설정한 뒤 다시 확인해 주세요"
		return a
	}
	a.Status = "needs_skills"
	a.Reason = "동봉 스킬을 설치해 주세요"
	return a
}

func geminiInvocation(dir string) ([]string, []string, error) {
	typ := geminiAuth()
	if typ == "" {
		return nil, nil, errors.New("Gemini 인증이 필요합니다")
	}
	profileDir, err := os.MkdirTemp(dir, "gemini-profile-")
	if err != nil {
		return nil, nil, err
	}
	configDir := filepath.Join(profileDir, ".gemini")
	if err := os.Mkdir(configDir, 0700); err != nil {
		return nil, nil, err
	}
	if typ == "oauth-personal" {
		for _, file := range []string{"oauth_creds.json", "google_accounts.json"} {
			src := filepath.Join(geminiHome(), file)
			if _, err := os.Stat(src); errors.Is(err, os.ErrNotExist) && file == "google_accounts.json" {
				continue
			}
			// Only the authentication files are shared with the isolated CLI profile.
			if err := os.Symlink(src, filepath.Join(configDir, file)); err != nil {
				return nil, nil, err
			}
		}
	}
	settings := fmt.Sprintf(`{"tools":{"core":[]},"security":{"auth":{"selectedType":%q}},"hooksConfig":{"enabled":false},"mcp":{"allowed":["vibe-no-servers"]}}`, typ)
	if err := os.WriteFile(filepath.Join(configDir, "settings.json"), []byte(settings), 0600); err != nil {
		return nil, nil, err
	}
	policy := filepath.Join(dir, "vibe-policy.toml")
	if err := os.WriteFile(policy, []byte("[[rule]]\ntoolName = \"*\"\ndecision = \"deny\"\npriority = 999\n"), 0600); err != nil {
		return nil, nil, err
	}
	env := append(os.Environ(), "GEMINI_CLI_HOME="+profileDir)
	return []string{"--approval-mode", "plan", "--admin-policy", policy, "--allowed-mcp-server-names", "vibe-no-servers", "--extensions", "vibe-no-extensions", "--output-format", "json", "-p", "Read the request supplied on standard input."}, env, nil
}

func runProvider(ctx context.Context, id, dir, input string) (string, error) {
	var args, env []string
	var err error
	switch id {
	case "codex":
		args = []string{"exec", "--ignore-user-config", "--ignore-rules", "--ephemeral", "--sandbox", "read-only", "-c", `approval_policy="never"`, "-c", `web_search="disabled"`}
		args = append(args, codexRestrictions()...)
		args = append(args, "--skip-git-repo-check", "--json", "-")
	case "claude":
		args = []string{"-p", "--safe-mode", "--tools", "", "--strict-mcp-config", "--mcp-config", `{"mcpServers":{}}`, "--no-session-persistence", "--output-format", "json"}
	case "gemini":
		args, env, err = geminiInvocation(dir)
		if err != nil {
			return "", err
		}
	default:
		return "", errors.New("지원하지 않는 CLI입니다")
	}
	path, err := exec.LookPath(id)
	if err != nil {
		return "", err
	}
	out, err := invoke(ctx, path, dir, input, env, args)
	if err != nil {
		return "", err
	}
	var answer string
	if id == "codex" {
		complete := false
		for _, line := range strings.Split(strings.TrimSpace(out), "\n") {
			var e struct {
				Type string
				Item struct{ Type, Text string }
			}
			if err := json.Unmarshal([]byte(line), &e); err != nil {
				return "", errors.New("Codex 사건을 읽을 수 없습니다")
			}
			switch e.Type {
			case "turn.failed", "error":
				return "", errors.New("Codex 요청이 실패했습니다")
			case "item.completed":
				if e.Item.Type == "agent_message" {
					answer = e.Item.Text
				}
			case "turn.completed":
				complete = true
			}
		}
		if !complete {
			return "", errors.New("Codex 응답이 중단되었습니다")
		}
	} else {
		var e struct {
			Result, Response string
			IsError          bool `json:"is_error"`
			Error            json.RawMessage
		}
		if err := json.Unmarshal([]byte(out), &e); err != nil || e.IsError || (len(e.Error) > 0 && string(e.Error) != "null") {
			return "", errors.New("CLI가 정상 응답을 반환하지 않았습니다")
		}
		if id == "claude" {
			answer = e.Result
		} else {
			answer = e.Response
		}
	}
	if strings.TrimSpace(answer) == "" {
		return "", errors.New("CLI 응답이 비어 있습니다")
	}
	return answer, nil
}
