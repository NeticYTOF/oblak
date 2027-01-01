package main

// The conversions from Slack's JSON to ours, held against fixtures written by
// hand from Slack's own documentation of its message, channel, user and file
// objects. No fixture here came out of our parser: if one of them stops being
// understood, the change was ours and not Slack's.

import (
	"encoding/json"
	"strings"
	"testing"
)

func parse(t *testing.T, raw string, into interface{}) {
	t.Helper()
	if err := json.Unmarshal([]byte(raw), into); err != nil {
		t.Fatalf("fixture did not parse: %v\n%s", err, raw)
	}
}

func TestAMessageFromAPersonKeepsItsOwnWords(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","user":"U01","text":"on it","ts":"1700000000.000100",
		"thread_ts":"1699999999.000001","reply_count":2,"reply_users":["U02","U03"]}`, &m)

	w := m.wire("C01")
	if w.ChannelID != "C01" || w.TS != "1700000000.000100" || w.UserID != "U01" || w.Text != "on it" {
		t.Fatalf("got %+v", w)
	}
	if w.ThreadTS != "1699999999.000001" || w.ReplyCount != 2 || len(w.ReplyUsers) != 2 {
		t.Fatalf("thread fields: %+v", w)
	}
	if w.BotName != "" || w.IsSystem || w.Broadcast || w.Pinned {
		t.Fatalf("a person's message was marked: %+v", w)
	}
}

func TestAnAppMessageWithNoTextIsReadFromItsBlocks(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","subtype":"bot_message","bot_id":"B01","username":"deploybot",
		"ts":"1700000000.000200","blocks":[{"type":"section","text":{"type":"mrkdwn","text":"build 431 is green"}}]}`, &m)

	w := m.wire("C01")
	if w.Text != "build 431 is green" {
		t.Fatalf("text = %q", w.Text)
	}
	if w.BotName != "deploybot" {
		t.Fatalf("bot name = %q", w.BotName)
	}
	if w.UserID != "" {
		t.Fatalf("an app was given a person's id: %q", w.UserID)
	}
}

func TestAnAppWithNoNameOfItsOwnIsCalledApp(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","subtype":"bot_message","ts":"1","blocks":[]}`, &m)

	w := m.wire("C01")
	if w.BotName != "app" {
		t.Fatalf("bot name = %q", w.BotName)
	}
	if w.Text != "" {
		t.Fatalf("text = %q", w.Text)
	}
}

func TestAnAppMayBeNamedByItsProfileInstead(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","subtype":"bot_message","ts":"1","bot_profile":{"name":"Standup"}}`, &m)

	if w := m.wire("C01"); w.BotName != "Standup" {
		t.Fatalf("bot name = %q", w.BotName)
	}
}

func TestAMeMessageIsWrappedInUnderscores(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","subtype":"me_message","user":"U01","text":"back in ten","ts":"1"}`, &m)

	if w := m.wire("C01"); w.Text != "_back in ten_" {
		t.Fatalf("text = %q", w.Text)
	}
}

func TestAThreadBroadcastSaysSoAndAnEditKeepsItsTime(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","subtype":"thread_broadcast","user":"U01","text":"also here","ts":"1",
		"edited":{"user":"U01","ts":"1700000001.000000"}}`, &m)

	w := m.wire("C01")
	if !w.Broadcast {
		t.Fatal("a thread broadcast was not marked as one")
	}
	if w.EditedTS != "1700000001.000000" {
		t.Fatalf("edited ts = %q", w.EditedTS)
	}
}

func TestAPinnedMessageIsMarkedPinned(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","user":"U01","text":"read this","ts":"1","pinned_to":["C01"]}`, &m)

	if w := m.wire("C01"); !w.Pinned {
		t.Fatal("a message pinned to a channel was not marked pinned")
	}
}

func TestFilesSlackKeptAreTheOnlyOnesShown(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","user":"U01","ts":"1","files":[
		{"id":"F01","name":"plan.md","mimetype":"text/markdown","size":12,
		 "url_private":"https://files.slack.com/files-pri/T01-F01/plan.md"},
		{"id":"F02","mode":"tombstone","name":"gone.txt"}]}`, &m)

	w := m.wire("C01")
	if len(w.Files) != 1 {
		t.Fatalf("files = %+v", w.Files)
	}
	got := w.Files[0]
	if got.ID != "F01" || got.Name != "plan.md" || got.Mimetype != "text/markdown" || got.Bytes != 12 {
		t.Fatalf("file = %+v", got)
	}
	if got.URL != "https://files.slack.com/files-pri/T01-F01/plan.md" {
		t.Fatalf("url = %q", got.URL)
	}
}

func TestAFileWithNoNameIsCalledByItsTitle(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","files":[{"id":"F01","title":"screenshot.png"}]}`, &m)

	w := m.wire("C01")
	if len(w.Files) != 1 || w.Files[0].Name != "screenshot.png" {
		t.Fatalf("files = %+v", w.Files)
	}
}

func TestAnAttachmentGoesUnderTheMessageAsAQuote(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","user":"U01","text":"see this","ts":"1",
		"attachments":[{"title":"release notes","text":"three fixes"}]}`, &m)

	want := "see this\n&gt; *release notes*\n&gt; three fixes"
	if w := m.wire("C01"); w.Text != want {
		t.Fatalf("text = %q, wanted %q", w.Text, want)
	}
}

func TestAnAttachmentThatIsOnlyAFallbackIsStillSaid(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","user":"U01","ts":"1","attachments":[{"fallback":"a link to something"}]}`, &m)

	if w := m.wire("C01"); w.Text != "&gt; a link to something" {
		t.Fatalf("text = %q", w.Text)
	}
}

func TestALongAttachmentIsCutAtFiveHundredRunes(t *testing.T) {
	long := strings.Repeat("a", 501)
	var m slackMessage
	parse(t, `{"type":"message","user":"U01","ts":"1","attachments":[{"text":"`+long+`"}]}`, &m)

	w := m.wire("C01")
	body := strings.TrimPrefix(w.Text, "&gt; ")
	if n := len([]rune(body)); n != 501 {
		t.Fatalf("body is %d runes, wanted 500 and an ellipsis", n)
	}
	if !strings.HasSuffix(body, "\u2026") {
		t.Fatalf("body does not end in an ellipsis: %q", body[len(body)-8:])
	}
}

func TestBlocksKeepTheWordsAndDropTheLayout(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[
		{"type":"header","text":{"type":"plain_text","text":"today"}},
		{"type":"section","text":{"type":"mrkdwn","text":"two things"}},
		{"type":"divider"},
		{"type":"actions","elements":[{"type":"button","text":{"type":"plain_text","text":"go"}}]}]}`, &m)

	want := "*today*\ntwo things\n\u2014\u2014\u2014\n_app buttons can't be pressed from oblak_"
	if w := m.wire("C01"); w.Text != want {
		t.Fatalf("text = %q, wanted %q", w.Text, want)
	}
}

func TestRichTextKeepsTheShapeOfTheWords(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_section","elements":[
			{"type":"text","text":"bold","style":{"bold":true}},
			{"type":"text","text":" and "},
			{"type":"link","url":"https://example.com","text":"a link"},
			{"type":"emoji","name":"tada"}]}]}]}`, &m)

	want := "*bold* and <https://example.com|a link>:tada:"
	if w := m.wire("C01"); w.Text != want {
		t.Fatalf("text = %q, wanted %q", w.Text, want)
	}
}

func TestBlocksThatAreNotJSONSayNothing(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","text":"the words","blocks":"not a list"}`, &m)

	if w := m.wire("C01"); w.Text != "the words" {
		t.Fatalf("text = %q", w.Text)
	}
}

func TestWhichSubtypesAreSlackTalking(t *testing.T) {
	for _, s := range []string{"", "bot_message", "file_share", "me_message", "thread_broadcast",
		"file_comment", "tombstone"} {
		if system(s) {
			t.Errorf("%q was taken as Slack talking rather than a person", s)
		}
	}
	// a huddle is Slack talking: ui-spec 3.2 says a huddle already running shows as a system line
	// in the channel. until 1 jan it was drawn as a person's message with no words in it.
	for _, s := range []string{"channel_join", "channel_leave", "channel_topic", "pinned_item", "reminder_add",
		"huddle_thread"} {
		if !system(s) {
			t.Errorf("%q was taken as a person rather than Slack", s)
		}
	}
}

func TestAChannelIsAChannel(t *testing.T) {
	var ch slackChannel
	parse(t, `{"id":"C01","name":"general","num_members":12,"topic":{"value":"hello"},
		"purpose":{"value":"the front door"}}`, &ch)

	w := ch.wire()
	if w.Kind != "channel" || w.ID != "C01" || w.Name != "general" {
		t.Fatalf("channel = %+v", w)
	}
	if w.Topic != "hello" || w.Purpose != "the front door" || w.MemberCount != 12 {
		t.Fatalf("channel = %+v", w)
	}
	if !w.IsMember {
		t.Fatal("a channel with no is_member was taken as one you are not in")
	}
}

func TestAChannelYouAreNotInSaysSo(t *testing.T) {
	var ch slackChannel
	parse(t, `{"id":"C02","name":"elsewhere","is_member":false,"is_archived":true}`, &ch)

	w := ch.wire()
	if w.IsMember {
		t.Fatal("is_member false was read as true")
	}
	if !w.IsArchived {
		t.Fatal("is_archived was lost")
	}
}

func TestADirectMessageIsADirectMessage(t *testing.T) {
	var ch slackChannel
	parse(t, `{"id":"D01","user":"U02","is_im":true}`, &ch)
	if w := ch.wire(); w.Kind != "dm" || w.UserID != "U02" || !w.IsMember {
		t.Fatalf("dm = %+v", w)
	}

	var byID slackChannel
	parse(t, `{"id":"D02","user":"U03"}`, &byID)
	if w := byID.wire(); w.Kind != "dm" || w.UserID != "U03" {
		t.Fatalf("a D id without is_im = %+v", w)
	}
}

func TestAGroupDirectMessageIsNamedAfterThePeopleInIt(t *testing.T) {
	var ch slackChannel
	parse(t, `{"id":"G01","name":"mpdm-alice--bob--carol-1","is_mpim":true}`, &ch)

	w := ch.wire()
	if w.Kind != "group_dm" {
		t.Fatalf("kind = %q", w.Kind)
	}
	if w.Name != "alice, bob, carol" {
		t.Fatalf("name = %q", w.Name)
	}
}

func TestPrivateAndLegacyGroupChannelsAreBothPrivate(t *testing.T) {
	var ch slackChannel
	parse(t, `{"id":"C03","name":"secret","is_private":true}`, &ch)
	if w := ch.wire(); w.Kind != "private" {
		t.Fatalf("is_private kind = %q", w.Kind)
	}

	var group slackChannel
	parse(t, `{"id":"G02","name":"old","is_group":true}`, &group)
	if w := group.wire(); w.Kind != "private" {
		t.Fatalf("is_group kind = %q", w.Kind)
	}
}

func TestAUserShowsTheNameTheyChose(t *testing.T) {
	var u slackUser
	parse(t, `{"id":"U01","name":"aarav","tz":"Asia/Kolkata","tz_offset":19800,"profile":{
		"real_name":"Aarav Singh","display_name":"aarav","title":"engineer","email":"a@example.com",
		"pronouns":"he/him","status_emoji":":wave:","status_text":"back soon"}}`, &u)

	w := u.wire()
	if w.ID != "U01" || w.Name != "aarav" || w.DisplayName != "aarav" || w.RealName != "Aarav Singh" {
		t.Fatalf("user = %+v", w)
	}
	if w.TZ != "Asia/Kolkata" || w.TZOffset != 19800 {
		t.Fatalf("time = %+v", w)
	}
	if w.Title != "engineer" || w.Email != "a@example.com" || w.Pronouns != "he/him" {
		t.Fatalf("profile = %+v", w)
	}
	if w.StatusEmoji != ":wave:" || w.StatusText != "back soon" {
		t.Fatalf("status = %+v", w)
	}
}

func TestAUserWithNoDisplayNameFallsBackToTheirRealOne(t *testing.T) {
	var u slackUser
	parse(t, `{"id":"U01","name":"aarav","profile":{"real_name":"Aarav Singh"},"deleted":true,"is_bot":false}`, &u)

	w := u.wire()
	if w.DisplayName != "Aarav Singh" {
		t.Fatalf("display name = %q", w.DisplayName)
	}
	if !w.IsDeleted || w.IsBot {
		t.Fatalf("user = %+v", w)
	}
}

func TestAUserWithNeitherNameFallsBackToTheirHandle(t *testing.T) {
	// the last of the three: a person with a handle and nothing else is drawn
	// as the handle rather than as an empty line in the sidebar
	var u slackUser
	parse(t, `{"id":"U01","name":"aarav"}`, &u)

	if w := u.wire(); w.DisplayName != "aarav" {
		t.Fatalf("display name = %q, wanted the handle", w.DisplayName)
	}
}

func TestThePublicSessionCarriesNoTokenAndNoCookie(t *testing.T) {
	s := session{TeamID: "T01", TeamName: "acme", UserID: "U01", UserName: "aarav",
		Token: "xoxc-a-token", Cookie: "d=xoxd-a-cookie"}

	p := s.public("live")
	raw, err := json.Marshal(p)
	if err != nil {
		t.Fatalf("marshal: %v", err)
	}
	said := string(raw)
	if strings.Contains(said, "xoxc") || strings.Contains(said, "xoxd") {
		t.Fatalf("a secret went out to the ui: %s", said)
	}
	if p.TeamID != "T01" || p.TeamName != "acme" || p.UserID != "U01" || p.UserName != "aarav" || p.State != "live" {
		t.Fatalf("public session = %+v", p)
	}
}

func TestARichTextListKeepsItsItemsAndLosesTheBulletCharacter(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_list","elements":[
			{"type":"rich_text_section","elements":[{"type":"text","text":"one"}]},
			{"type":"rich_text_section","elements":[{"type":"text","text":"two"}]}]}]}]}`, &m)

	want := "\u2022 one\n\u2022 two"
	if w := m.wire("C01"); w.Text != want {
		t.Fatalf("text = %q, wanted %q", w.Text, want)
	}
}

func TestAQuoteAndAPreformattedBlockKeepTheirMarks(t *testing.T) {
	var quoted slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_quote","elements":[{"type":"text","text":"what they said"}]}]}]}`, &quoted)
	if got, want := quoted.wire("C01").Text, "&gt; what they said"; got != want {
		t.Fatalf("quote = %q, wanted %q", got, want)
	}

	var code slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_preformatted","elements":[{"type":"text","text":"cargo check"}]}]}]}`, &code)
	if got, want := code.wire("C01").Text, "```cargo check```"; got != want {
		t.Fatalf("preformatted = %q, wanted %q", got, want)
	}
}

func TestAContextElementIsTheWordsInIt(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"context","elements":[
		{"type":"plain_text","text":"posted by a bot"},
		{"type":"mrkdwn","text":"in #general"}]}]}`, &m)

	if got, want := m.wire("C01").Text, "posted by a bot  in #general"; got != want {
		t.Fatalf("text = %q, wanted %q", got, want)
	}
}

func TestAnAttachmentWithAServiceAndAPretextReadsTopToBottom(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","user":"U01","ts":"1","attachments":[
		{"service_name":"github","pretext":"via the app","title":"a title","text":"the body"}]}`, &m)

	want := "&gt; *github*\n&gt; via the app\n&gt; *a title*\n&gt; the body"
	if got := m.wire("C01").Text; got != want {
		t.Fatalf("text = %q, wanted %q", got, want)
	}
}

func TestTheWireChannelDoesNotInventNotifyOrPresence(t *testing.T) {
	var ch slackChannel
	parse(t, `{"id":"C01","name":"general"}`, &ch)

	// commands.go fills Notify from what somebody set and Presence from the
	// socket; the conversion itself must not make either up.
	w := ch.wire()
	if w.Notify != "" || w.Presence != "" {
		t.Fatalf("channel = %+v", w)
	}
}

func TestUsersChannelsAndBroadcastsKeepTheirMarks(t *testing.T) {
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_section","elements":[
			{"type":"user","user_id":"U01"},
			{"type":"text","text":" and "},
			{"type":"channel","channel_id":"C01"},
			{"type":"broadcast","range":"here"}]}]}]}`, &m)

	want := "<@U01> and <#C01><!here>"
	if got := m.wire("C01").Text; got != want {
		t.Fatalf("text = %q, wanted %q", got, want)
	}
}

func TestStruckAndCodedTextKeepTheirMarks(t *testing.T) {
	var struck slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_section","elements":[{"type":"text","text":"gone","style":{"strike":true}}]}]}]}`, &struck)
	if got, want := struck.wire("C01").Text, "~gone~"; got != want {
		t.Fatalf("struck = %q, wanted %q", got, want)
	}

	var coded slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_section","elements":[{"type":"text","text":"cargo check","style":{"code":true}}]}]}]}`, &coded)
	if got, want := coded.wire("C01").Text, "`cargo check`"; got != want {
		t.Fatalf("coded = %q, wanted %q", got, want)
	}
}

func TestStyledTextWithSpacesRoundItIsLeftAsItWas(t *testing.T) {
	// the marks would land inside the spaces and read as a broken word
	var m slackMessage
	parse(t, `{"type":"message","ts":"1","blocks":[{"type":"rich_text","elements":[
		{"type":"rich_text_section","elements":[{"type":"text","text":" padded ","style":{"bold":true}}]}]}]}`, &m)

	if got, want := m.wire("C01").Text, " padded "; got != want {
		t.Fatalf("text = %q, wanted %q", got, want)
	}
}
