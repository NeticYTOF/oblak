package main

// The small helpers in commands.go that need no account and no network: how a
// Slack error is recognised, what a command with nothing to say answers, the
// order a list of sections is followed in, Slack's word for how much to say,
// which errors are worth trying again, and a comma-written list.

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"net/url"
	"testing"
)

func TestSaidRecognisesSlacksOwnCodes(t *testing.T) {
	err := &apiError{Code: "channel_not_found"}

	if !said(err, "channel_not_found") {
		t.Fatal("a Slack code that was asked for was not recognised")
	}
	if said(err, "not_in_channel") {
		t.Fatal("a code that was not asked for was recognised")
	}
	if !said(err, "not_in_channel", "channel_not_found") {
		t.Fatal("the second of two codes was not recognised")
	}
	if said(errors.New("a plain error"), "channel_not_found") {
		t.Fatal("an error that is not Slack's was taken as Slack's")
	}
	if said(nil, "channel_not_found") {
		t.Fatal("no error at all was taken as a Slack code")
	}
}

func TestSaidFindsACodeInsideAWrappedError(t *testing.T) {
	err := fmt.Errorf("while opening the channel: %w", &apiError{Code: "channel_not_found"})

	if !said(err, "channel_not_found") {
		t.Fatal("a wrapped Slack code was not found")
	}
}

func TestSaidWithNoCodesIsAnySlackCode(t *testing.T) {
	if !said(&apiError{Code: "anything_at_all"}) {
		t.Fatal("a Slack error with no code asked for was not recognised")
	}
	if said(errors.New("a plain error")) {
		t.Fatal("an error that is not Slack's was taken as Slack's")
	}
}

func TestDoneForgivesWhatWasAlreadySo(t *testing.T) {
	if data, err := done(nil); data != nil || err != nil {
		t.Fatalf("done of nothing = %v, %v", data, err)
	}

	already := &apiError{Code: "already_in_channel"}
	if data, err := done(already, "already_in_channel"); data != nil || err != nil {
		t.Fatalf("done of what was already so = %v, %v", data, err)
	}

	refused := &apiError{Code: "not_allowed"}
	data, err := done(refused, "already_in_channel")
	if data != nil || err == nil {
		t.Fatalf("a refusal was forgiven: %v, %v", data, err)
	}
	if !errors.Is(err, refused) {
		t.Fatalf("the refusal came back as %v", err)
	}
}

func section(id, next string) slackSection {
	return slackSection{ID: id, Next: next}
}

func TestInOrderFollowsTheChainEachSectionHolds(t *testing.T) {
	got := inOrder([]slackSection{section("s3", ""), section("s1", "s2"), section("s2", "s3")})

	if len(got) != 3 {
		t.Fatalf("%d sections, wanted 3", len(got))
	}
	for i, want := range []string{"s1", "s2", "s3"} {
		if got[i].ID != want {
			t.Fatalf("position %d is %q, wanted %q", i, got[i].ID, want)
		}
	}
}

func TestInOrderLosesNothingWhenTheChainIsBroken(t *testing.T) {
	// b points at a section that is not in the list, and c is not in any chain
	got := inOrder([]slackSection{section("a", "b"), section("b", "gone"), section("c", "")})

	seen := map[string]bool{}
	for _, s := range got {
		seen[s.ID] = true
	}
	for _, want := range []string{"a", "b", "c"} {
		if !seen[want] {
			t.Fatalf("%q was lost: %+v", want, got)
		}
	}
	if len(got) != 3 {
		t.Fatalf("%d sections came back, wanted 3", len(got))
	}
}

func TestInOrderLosesNothingInACircle(t *testing.T) {
	got := inOrder([]slackSection{section("a", "b"), section("b", "a")})

	if len(got) != 2 {
		t.Fatalf("%d sections came back, wanted 2: %+v", len(got), got)
	}
	seen := map[string]bool{}
	for _, s := range got {
		if seen[s.ID] {
			t.Fatalf("%q came back twice", s.ID)
		}
		seen[s.ID] = true
	}
}

func TestInOrderOfNothingIsNothing(t *testing.T) {
	if got := inOrder(nil); len(got) != 0 {
		t.Fatalf("got %+v", got)
	}
}

func TestLevelIsOneOfThreeOrNothing(t *testing.T) {
	for word, want := range map[string]string{
		"everything":   "everything",
		"all":          "everything",
		"mentions":     "mentions",
		"mentions_dms": "mentions",
		"nothing":      "nothing",
		"none":         "nothing",
		"":             "",
		"loud":         "",
	} {
		if got := level(word); got != want {
			t.Errorf("level(%q) = %q, wanted %q", word, got, want)
		}
	}
}

func TestPassingIsWhatWillNotBeThereNextTime(t *testing.T) {
	if passing(nil) != nil {
		t.Fatal("no error was taken as worth trying again")
	}
	if passing(&rateLimit{3}) == nil {
		t.Fatal("a rate limit was not taken as worth trying again")
	}
	if passing(&url.Error{Op: "Post", URL: "https://acme.slack.com/api", Err: errors.New("no route")}) == nil {
		t.Fatal("a lost connection was not taken as worth trying again")
	}
	if passing(errSessionDead) == nil {
		t.Fatal("a dead session was not taken as worth trying again")
	}
	if passing(&apiError{Code: "channel_not_found"}) != nil {
		t.Fatal("a plain refusal was taken as worth trying again")
	}
}

func TestListedKeepsTheWordsAndDropsTheCommas(t *testing.T) {
	got := listed(" ferry, notes ,, later ")
	want := []string{"ferry", "notes", "later"}
	if len(got) != len(want) {
		t.Fatalf("got %q, wanted %q", got, want)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Fatalf("got %q, wanted %q", got, want)
		}
	}
	if got := listed(""); len(got) != 0 {
		t.Fatalf("an empty list came back as %q", got)
	}
	if got := listed(" , ,, "); len(got) != 0 {
		t.Fatalf("commas alone came back as %q", got)
	}
}

func TestADirectMessageIsNamedAfterThePersonInIt(t *testing.T) {
	var buf bytes.Buffer
	w := &workspace{out: newConn(&buf), ctx: context.Background(), users: map[string]wireUser{}}

	w.meet(wireUser{ID: "U02", Name: "bob.smith", DisplayName: "bob"})
	if got := w.named(wireChannel{Kind: "dm", UserID: "U02"}); got.Name != "bob" {
		t.Fatalf("a dm is named %q", got.Name)
	}
}

func TestADirectMessageFallsBackToTheirHandle(t *testing.T) {
	var buf bytes.Buffer
	w := &workspace{out: newConn(&buf), ctx: context.Background(), users: map[string]wireUser{}}

	w.meet(wireUser{ID: "U02", Name: "bob.smith"})
	if got := w.named(wireChannel{Kind: "dm", UserID: "U02"}); got.Name != "bob.smith" {
		t.Fatalf("a dm is named %q", got.Name)
	}
}

func TestSomebodyWhoLeftIsMarkedGone(t *testing.T) {
	var buf bytes.Buffer
	w := &workspace{out: newConn(&buf), ctx: context.Background(), users: map[string]wireUser{}}

	w.meet(wireUser{ID: "U02", Name: "bob", DisplayName: "bob", IsDeleted: true})
	if got := w.named(wireChannel{Kind: "dm", UserID: "U02"}); got.Name != "bob (gone)" {
		t.Fatalf("a dm to somebody who left is named %q", got.Name)
	}
}

func TestADirectMessageToSomebodyWeDoNotKnowIsNamedByTheirId(t *testing.T) {
	var buf bytes.Buffer
	w := &workspace{out: newConn(&buf), ctx: context.Background(), users: map[string]wireUser{}}

	if got := w.named(wireChannel{Kind: "dm", UserID: "U09"}); got.Name != "U09" {
		t.Fatalf("a dm to a stranger is named %q", got.Name)
	}
}

func TestAChannelIsNotRenamed(t *testing.T) {
	var buf bytes.Buffer
	w := &workspace{out: newConn(&buf), ctx: context.Background(), users: map[string]wireUser{}}

	if got := w.named(wireChannel{Kind: "channel", Name: "general"}); got.Name != "general" {
		t.Fatalf("a channel was renamed %q", got.Name)
	}
}

func TestPeopleAreThePeopleInTheMessages(t *testing.T) {
	got := people([]wireMessage{
		{UserID: "U01", Text: "hi <@U02> and <@U03>, and again <@U02>"},
		{UserID: "U01", ReplyUsers: []string{"U04", "U05", "U06", "U07"},
			Reactions: []wireReaction{{Name: "tada", Users: []string{"U08", "U09", "U10", "U11", "U12", "U13", "U14"}}}},
	})

	want := []string{"U01", "U02", "U03", "U04", "U05", "U06", "U08", "U09", "U10", "U11", "U12", "U13"}
	if len(got) != len(want) {
		t.Fatalf("people = %q, wanted %q", got, want)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Fatalf("people = %q, wanted %q", got, want)
		}
	}
}

func TestPeopleSkipWhatIsEmptyAndWhatIsABot(t *testing.T) {
	got := people([]wireMessage{{UserID: "", Text: "no mentions here"}, {UserID: "U02", BotName: "deploybot"}})

	if len(got) != 1 || got[0] != "U02" {
		t.Fatalf("people = %q", got)
	}
}

func TestAnEditSaysSoWithoutTheSocket(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"chat.update": `{"ok":true,"channel":"C1","ts":"1700000000.000100","text":"the new words"}`,
	})
	var buf bytes.Buffer
	w := aWorkspaceFor(srv.URL)
	w.out = newConn(&buf)
	w.who = session{UserID: "U01"}

	reply, err := w.edit(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", Text: "the new words"})
	if err != nil {
		t.Fatalf("edit: %v", err)
	}
	if reply != nil {
		t.Errorf("edit answered %v, and the client reads nothing from it", reply)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "chat.update" {
		t.Fatalf("edit posted %+v", all)
	}
	for field, want := range map[string]string{"channel": "C1", "ts": "1700000000.000100", "text": "the new words"} {
		if v := all[0].form.Get(field); v != want {
			t.Errorf("edit sent %s=%q, wanted %q", field, v, want)
		}
	}
	said := eventsOf(t, &buf)
	if len(said) != 1 || said[0].Event != "message_changed" {
		t.Fatalf("edit said %+v, wanted one message_changed", said)
	}
	for field, want := range map[string]string{"channel_id": "C1", "ts": "1700000000.000100", "text": "the new words", "user_id": "U01"} {
		if got := said[0].Data[field]; got != want {
			t.Errorf("the event carries %s=%v, wanted %q", field, got, want)
		}
	}
	if got, _ := said[0].Data["edited_ts"].(string); got == "" {
		t.Error("the event does not say it is an edit")
	}
}

func TestAnEditSlackRefusesSaysNothing(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"chat.update": `{"ok":false,"error":"cant_update_message"}`,
	})
	var buf bytes.Buffer
	w := aWorkspaceFor(srv.URL)
	w.out = newConn(&buf)
	w.who = session{UserID: "U01"}

	if _, err := w.edit(context.Background(), args{ChannelID: "C1", TS: "1.1", Text: "no"}); err == nil {
		t.Fatal("a refused edit came back as done")
	}
	if said := eventsOf(t, &buf); len(said) != 0 {
		t.Errorf("a refused edit said %+v", said)
	}
}

func TestAnEditWithTheSocketUpLeavesItToSlack(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"chat.update": `{"ok":true,"channel":"C1","ts":"1700000000.000100","text":"the new words"}`,
	})
	var buf bytes.Buffer
	w := aWorkspaceFor(srv.URL)
	w.out = newConn(&buf)
	w.who = session{UserID: "U01"}
	w.sock, w.live = &socket{}, true

	if _, err := w.edit(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", Text: "the new words"}); err != nil {
		t.Fatalf("edit: %v", err)
	}
	if said := eventsOf(t, &buf); len(said) != 0 {
		t.Errorf("with a socket up the edit said %+v, and Slack will say it too", said)
	}
}

func TestAnEditDuringAReconnectIsSaid(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"chat.update": `{"ok":true,"channel":"C1","ts":"1700000000.000100","text":"the new words"}`,
	})
	var buf bytes.Buffer
	w := aWorkspaceFor(srv.URL)
	w.out = newConn(&buf)
	w.who = session{UserID: "U01"}
	// dialled and not yet live: the socket exists, hello has not arrived, so Slack
	// is not delivering anything and an edit has to say so itself.
	w.sock, w.live = &socket{}, false

	if _, err := w.edit(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", Text: "the new words"}); err != nil {
		t.Fatalf("edit: %v", err)
	}
	said := eventsOf(t, &buf)
	if len(said) != 1 || said[0].Event != "message_changed" {
		t.Fatalf("an edit during a reconnect said %+v, wanted one message_changed", said)
	}
	if got := said[0].Data["text"]; got != "the new words" {
		t.Errorf("the event carries %v", got)
	}
}

// set_profile says the new name itself instead of waiting for Slack to say it back. Whether
// Slack sends user_change for your own change is one of the six unknowns in docs/audits.md
// 37.4, and the client must not depend on the answer: a name that stays the old one until the
// next start reads as a change that was refused.
func TestOurOwnProfileChangeIsSaidWithoutWaitingForSlack(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)
	w.who.UserID = "U01"

	if _, err := w.setProfile(context.Background(), args{Name: "display_name", Text: "Aarav"}); err != nil {
		t.Fatalf("setProfile: %v", err)
	}

	u, had := w.user("U01")
	if !had {
		t.Fatal("our own record was not kept, so the sidebar would draw the old name")
	}
	if u.ID != "U01" || u.DisplayName != "Aarav" {
		t.Fatalf("our own record is %+v", u)
	}

	w.tellOurProfile("title", "engineer")
	if u, _ := w.user("U01"); u.DisplayName != "Aarav" || u.Title != "engineer" {
		t.Fatalf("the second field lost the first: %+v", u)
	}

	// a field the client does not know must not quietly rewrite the record
	w.tellOurProfile("something_else", "x")
	if u, _ := w.user("U01"); u.Title != "engineer" || u.DisplayName != "Aarav" {
		t.Fatalf("an unknown field changed the record: %+v", u)
	}

	// one call to slack, the profile set, and nothing asked about the change afterwards
	all := seen()
	if len(all) != 1 || all[0].method != "users.profile.set" {
		t.Fatalf("posted %+v, wanted only the profile set", all)
	}
	wanted := `{"display_name":"Aarav"}`
	if got := all[0].form.Get("profile"); got != wanted {
		t.Fatalf("the profile sent is %q, wanted %q", got, wanted)
	}
}

// test for rule 8's emoji bound: slack has no ceiling on custom emoji, so the list is capped
// where it is handed over, and the answer says how many there were so a picker can admit what
// it is not showing.
func TestEmojiNamesAreCappedAndSayHowManyThereWere(t *testing.T) {
	body := []byte(`{"ok":true,"emoji":{`)
	for i := range 5000 {
		if i > 0 {
			body = append(body, ',')
		}
		body = append(body, []byte(fmt.Sprintf(`"e%04d":"https://e/x.png"`, i))...)
	}
	body = append(body, '}', '}')
	srv, _ := aSlackThatAnswers(t, map[string]string{"emoji.list": string(body)})
	w := aWorkspaceFor(srv.URL)

	got, err := w.emojiList(context.Background(), args{})
	if err != nil {
		t.Fatalf("emojiList: %v", err)
	}
	answered := got.(obj)
	names, ok := answered["names"].([]string)
	if !ok {
		t.Fatalf("names = %v", answered["names"])
	}
	if len(names) != 4000 {
		t.Fatalf("%d names came back, wanted the cap of 4000", len(names))
	}
	if answered["total"] != 5000 {
		t.Fatalf("total = %v, wanted 5000 so the picker can say what it is not showing", answered["total"])
	}
	if names[0] != "e0000" || names[3999] != "e3999" {
		t.Fatalf("the names kept run %q to %q", names[0], names[3999])
	}
}
