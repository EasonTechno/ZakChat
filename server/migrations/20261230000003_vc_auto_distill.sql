-- 0.1.11: opt-in automatic persona re-distillation switch on the default policy.
-- Default false: new messages/impersonations no longer enqueue the debounced
-- auto re-distillation job (manual distillation stays available). Existing
-- rows are backfilled to false so old data never starts spending model tokens
-- after upgrade.
ALTER TABLE virtual_contact_policies ADD COLUMN IF NOT EXISTS auto_distill boolean;

UPDATE virtual_contact_policies
SET auto_distill = false
WHERE scope = 'default' AND auto_distill IS NULL;

ALTER TABLE virtual_contact_policies DROP CONSTRAINT IF EXISTS vc_policies_default_values;
ALTER TABLE virtual_contact_policies ADD CONSTRAINT vc_policies_default_values CHECK (
    scope <> 'default'
    OR (auto_reply IS NOT NULL AND allow_tools IS NOT NULL
        AND auto_accept_friends IS NOT NULL AND auto_distill IS NOT NULL)
);

ALTER TABLE virtual_contact_policies DROP CONSTRAINT IF EXISTS vc_policies_friend_shape;
ALTER TABLE virtual_contact_policies ADD CONSTRAINT vc_policies_friend_shape CHECK (
    scope <> 'friend' OR (auto_accept_friends IS NULL AND auto_distill IS NULL)
);
