SELECT r."name", r."credit", b."title", b."genre", b."life", b."language", b."stars", b."price" IS NULL
  FROM "book" b JOIN "reader" r ON r."id" = b."member_id" ORDER BY b."title";
