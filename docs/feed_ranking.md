# Order of the feed and of the reels

Home and Reels have two orders, side by side: **Highlights** and **Most recent**. The choice
is saved. Highlights puts popular recent posts first with rules that are the same for
everyone. It never profiles the reader.

## What it uses

| Data | Used |
| --- | --- |
| Time of publication | Yes |
| People who replied, boosted or liked | Yes, as a number |
| Accounts you follow, block or mute | Yes: you chose them |
| Reels already watched | Only to put them last |
| What you watch, for how long, open, search, like or comment | Never |
| Scores of authors, groups of similar readers | Never |

The order is computed on your device (`crates/fedi3_core/src/ranking.rs`).

## The formula

Each post starts from its time of publication and gains or loses some hours. The highest wins.

| Reason | Home | Reels |
| --- | --- | --- |
| You follow who shares it | +6 h | +4 h |
| It is a reply | −4 h | none |
| Each later post of the same account in 24 hours | up to −2 h, at most −12 h in all | same |
| Popularity | up to `36 × N / (N + 60)` h | up to `48 × N / (N + 10)` h |

`N` is how many posts arrived in the last 24 hours, counting at most 3 for each account. So
popularity adapts to the traffic. In Home it is worth at most 5 hours with 10 posts a day,
18 with 60 and 33 with 600. In Reels it is worth 24 hours already with 10.

The hours lost for the later posts of the same account follow the traffic in the same way:
they are multiplied by `N / (N + 60)` in Home and `N / (N + 10)` in Reels. With 10 posts a
day, who writes three posts in a row loses about half an hour on the first one, so it stays
next to the others; with 600 it loses almost 4 hours.

Popularity goes from 0 to 1 and is measured against the other posts of the last 72 hours, on
a logarithmic scale. Ten reactions are many on a small network and few on a large one.

- **Verified reactions** reached the device signed by who made them. A reply is worth 3, a
  boost 2, a like 1. A person counts once per post. Your own reactions and those of the
  author do not count.
- **Declared totals** come from the server of the post, which could invent them. They give
  at most half of the popularity, and the highest one is left out of the comparison.

Then:

- the same account does not appear twice in four posts in a row, if there are others
  at most twelve hours behind: a post of days ago does not pass a new one for this;
- in Reels one place every five goes to a reel with fewer than 3 points, drawn by lot;
- reels already watched go last.

The order is made when the feed opens and does not change while you read. New posts wait
behind their button. **Why am I seeing this**, in the menu of a post, lists its hours.

## Totals without names

A like only reaches the author of a post. For the others to know that a post is popular, a
public post declares how many people reacted in `likes`, `shares` and `replies`
(`totalItems`), the fields that Mastodon uses. It never says who.

When Highlights opens, the core asks for the totals of up to 40 recent posts, each at most
every 30 minutes. All recent posts take turns, read or not, so the requests do not reveal
what you read. Every other list of posts asks in the same way for all the posts of each page it
loads, whether you scroll to them or not. The servers of those posts do see a signed request from your account, as for
any post that the core fetches. In P2P-only mode nothing is asked.

## Boosts of the same post

When several accounts boost the same post, it appears once. The boost shown names the
others: "Boosted by Anna and 2 others". In Highlights this holds for the whole order; in
Most recent for each page that the app loads.

## What I missed

After at least 4 hours away, Home opens with the card **What I missed**. It covers the time
the app was closed, at most 7 days (2 days the first time), and only the accounts you
follow. It has two groups (`crates/fedi3_core/src/catchup.rs`):

- **They rarely post**: posts of accounts that sent at most 4 posts and boosts in the last
  30 days, and that you have followed for at least a week. At most 2 for each account, 20
  in all, newest first. Replies are left out.
- **Shared by several people**: posts boosted by two or more accounts you follow, each one
  once, the most shared first, 20 at most.

The posts stay the same until you close the card or are away again. Blocked and muted
accounts and muted words are left out as everywhere.

| Data | Used |
| --- | --- |
| Accounts you follow | Yes: you chose them |
| How much each of them published and boosted | Yes: it is what they did, not what you did |
| When the app was last open | Only to bound the period; it stays on the device |
| What you read, for how long, open, search, like or comment | Never |

## API

`GET /_fedi3/timeline/catchup` returns `quiet` and `shared`; `POST
/_fedi3/timeline/catchup/seen` closes the card. A boost that stands for several carries
`fedi3BoostedBy`, the other accounts that boosted the post.


`order=ranked` on `/_fedi3/timeline/{home,unified,federated,dht,discover,reels}`. The first
page also has `newest`, the ids of the latest arrivals. Each item has `fedi3Rank` with the
hours of every reason. The cursor is opaque. Without `order` nothing changes.
