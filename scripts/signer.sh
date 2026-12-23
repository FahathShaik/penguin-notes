#!/bin/sh
# The pair that updates are signed with: a secret, and the public half that is in the app.
#   scripts/signer.sh        prints the public half of the secret in UPDATE_SIGNING_KEY
#   scripts/signer.sh new    makes the pair once, gives the secret to GitHub and the other half to the app
set -eu
cd "$(dirname "$0")/.."

# Reads the secret. openssl wants the bytes that say what kind it is before it.
half() {
    { printf '\060\056\002\001\000\060\005\006\003\053\145\160\004\042\004\040'; base64 -d; } |
        openssl pkey -inform DER -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'
}

if [ "${1-}" != new ]; then
    printf %s "$UPDATE_SIGNING_KEY" | half
    exit
fi
umask 077
kept="${XDG_DATA_HOME:-$HOME/.local/share}/penguin-notes-release/update-signing-secret"
if [ ! -s "$kept" ]; then
    mkdir -p "$(dirname "$kept")"
    openssl rand -base64 32 > "$kept"
fi
# Only the run of a version tag gets to see the secret.
place=repos/FahathShaik/penguin-notes/environments/release
printf '{"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}}' |
    gh api --silent --method PUT "$place" --input -
if ! gh api "$place/deployment-branch-policies" --jq '.branch_policies[].name' | grep -qxF 'v*'; then
    gh api --silent --method POST "$place/deployment-branch-policies" -f name='v*' -f type=tag
fi
gh secret set UPDATE_SIGNING_KEY --env release --repo FahathShaik/penguin-notes < "$kept"
public=$(half < "$kept")
sed -i.old "/^const SIGNER/,/^};/s/None => \".*\"/None => \"$public\"/" src/update.rs
rm src/update.rs.old
echo "The app now accepts what is signed by $public"
echo "Keep a copy of this file somewhere safe. Without it, installed apps can never be updated again:"
echo "$kept"
