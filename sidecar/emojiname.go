package main

// Slack and the picker do not always use the same name for one emoji, so every place that matches a
// reaction by its name asks here first (review-log 730). The pairs are the ones the client can ground
// in its own `same_emoji` (crates/oblak-tui/src/emoji.rs), mirrored rather than shared: the sidecar
// cannot call into the client, and a pair missing here costs a count, not a message.

import "strings"

// emojiPairs are two names for one emoji. The first of each is the canonical one.
var emojiPairs = [][2]string{
	{"thumbsup", "+1"},
	{"the_horns", "sign_of_the_horns"},
	{"crossed_fingers", "hand_with_index_and_middle_fingers_crossed"},
	{"middle_finger", "reversed_hand_with_middle_finger_extended"},
	{"mostly_sunny", "sun_small_cloud"},
}

// canonEmoji is the name a reaction is keyed by: one of a pair, whichever way round it was told. A tone
// stays part of it, because each tone is drawn as its own reaction.
func canonEmoji(name string) string {
	base, tone := name, ""
	if i := strings.Index(name, "::skin-tone-"); i >= 0 {
		base, tone = name[:i], name[i:]
	}
	for _, p := range emojiPairs {
		if base == p[1] {
			base = p[0]
			break
		}
	}
	return base + tone
}

// sameEmoji says whether two names are one reaction.
func sameEmoji(a, b string) bool { return canonEmoji(a) == canonEmoji(b) }
