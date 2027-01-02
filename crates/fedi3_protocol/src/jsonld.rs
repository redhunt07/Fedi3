/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The JSON-LD context of the documents that an account and its relay publish.
use serde_json::Value;

/// The JSON-LD context of what this account publishes. Servers that read by it (Ghost,
/// Hollo, Friendica, Iceshrimp.NET) drop every property that has no definition here, and
/// refuse the whole document when an address in it does not answer.
pub fn context() -> Value {
    serde_json::json!([
        "https://www.w3.org/ns/activitystreams",
        "https://w3id.org/security/v1",
        {
            "manuallyApprovesFollowers": "as:manuallyApprovesFollowers",
            "sensitive": "as:sensitive",
            "Hashtag": "as:Hashtag",
            "quoteUrl": "as:quoteUrl",
            "alsoKnownAs": { "@id": "as:alsoKnownAs", "@type": "@id" },
            "movedTo": { "@id": "as:movedTo", "@type": "@id" },
            "toot": "http://joinmastodon.org/ns#",
            "Emoji": "toot:Emoji",
            "blurhash": "toot:blurhash",
            "discoverable": "toot:discoverable",
            "indexable": "toot:indexable",
            "featured": { "@id": "toot:featured", "@type": "@id" },
            "featuredTags": { "@id": "toot:featuredTags", "@type": "@id" },
            "schema": "http://schema.org#",
            "PropertyValue": "schema:PropertyValue",
            "value": "schema:value",
            "litepub": "http://litepub.social/ns#",
            "EmojiReact": "litepub:EmojiReact",
            "misskey": "https://misskey-hub.net/ns#",
            "_misskey_reaction": "misskey:_misskey_reaction",
            "_misskey_quote": "misskey:_misskey_quote",
            "sharkey": "https://joinsharkey.org/ns#",
            "backgroundUrl": "sharkey:backgroundUrl",
            "fedibird": "http://fedibird.com/ns#",
            "quoteUri": "fedibird:quoteUri",
            "quote": { "@id": "https://w3id.org/fep/044f#quote", "@type": "@id" },
            "quoteAuthorization": {
                "@id": "https://w3id.org/fep/044f#quoteAuthorization",
                "@type": "@id"
            },
            "QuoteAuthorization": "https://w3id.org/fep/044f#QuoteAuthorization",
            "QuoteRequest": "https://w3id.org/fep/044f#QuoteRequest",
            "gts": "https://gotosocial.org/ns#",
            "interactionPolicy": { "@id": "gts:interactionPolicy", "@type": "@id" },
            "canReply": { "@id": "gts:canReply", "@type": "@id" },
            "canQuote": { "@id": "gts:canQuote", "@type": "@id" },
            "automaticApproval": { "@id": "gts:automaticApproval", "@type": "@id" },
            "manualApproval": { "@id": "gts:manualApproval", "@type": "@id" },
            "interactingObject": { "@id": "gts:interactingObject", "@type": "@id" },
            "interactionTarget": { "@id": "gts:interactionTarget", "@type": "@id" }
        }
    ])
}

/// Puts [`context`] where there is none, or only the basic one.
pub fn add_context(document: &mut Value) {
    let basic = match document.get("@context") {
        None => true,
        Some(Value::String(only)) => only == "https://www.w3.org/ns/activitystreams",
        Some(_) => false,
    };
    if basic && document.is_object() {
        document["@context"] = context();
    }
}
