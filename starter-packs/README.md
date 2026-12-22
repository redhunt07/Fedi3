# Starter packs

`starter_packs.json` lists the accounts Fedi3 suggests to people who have just created
an account. The app downloads this file from `main` and falls back to the copy it ships
with, so a merged change reaches everyone without a release.

To propose a change, open a pull request that edits `starter_packs.json` and copies it to
`app/assets/starter_packs.json`. Rules:

- accounts of projects, organisations or publications, or of people who asked to be listed;
- public, active accounts, written as `user@host`;
- news packs list newsrooms with an editorial team, through their official account: a link
  verified by the server, the publisher's own Flipboard profile or its own domain. No
  unofficial bots that repost a site;
- posts in the last three months, checked when the account is added
  (`https://<server>/api/v1/accounts/lookup?acct=<user>` shows `last_status_at` and `moved`);
- 2 to 12 accounts per pack, with a title and a description in English and Italian;
- an account that asks to be removed is removed.

Nobody is followed automatically: the user picks the accounts.

`python3 scripts/tests/test_starter_packs.py` checks the format.
