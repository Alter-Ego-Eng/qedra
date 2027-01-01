SELECT h."name", d."name", h."helper_id" IS NULL FROM "hoist" h JOIN "driver" d ON d."id" = h."driver_id";
