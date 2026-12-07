package workspace

import "strings"

type turn struct {
	Input string `json:"input"`
	Reply string `json:"reply"`
}

// AddTurn commits a request receipt and its two visible messages together.
func (s *Store) AddTurn(projectID, chatID, requestID, input, reply string) error {
	if strings.TrimSpace(requestID) == "" || strings.TrimSpace(input) == "" || strings.TrimSpace(reply) == "" {
		return errInvalid
	}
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
	if existing, ok := p.Turns[chatID][requestID]; ok {
		if existing.Input != input {
			return errInvalid
		}
		return nil
	}
	if p.Turns == nil {
		p.Turns = make(map[string]map[string]turn)
	}
	if p.Turns[chatID] == nil {
		p.Turns[chatID] = make(map[string]turn)
	}
	p.Turns[chatID][requestID] = turn{Input: input, Reply: reply}
	p.appendMessage(chatID, "user", input)
	p.appendMessage(chatID, "assistant", reply)
	return s.write(state)
}

func (s *Store) TurnResult(projectID, chatID, requestID string) (input, reply string, found bool, err error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	state, err := s.read()
	if err != nil {
		return "", "", false, err
	}
	p, err := state.conversation(projectID, chatID)
	if err != nil {
		return "", "", false, err
	}
	t, found := p.Turns[chatID][requestID]
	return t.Input, t.Reply, found, nil
}
