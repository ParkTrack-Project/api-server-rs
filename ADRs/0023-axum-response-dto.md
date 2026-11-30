# ADR 0023. Единое преобразование DTO в HTTP-ответ через IntoResponse

**Статус** — Принято.

## Контекст

Обычные хендлеры камер возвращали DTO напрямую. В `zones`, `users`, `partners` и партнёрских хендлерах часть ответов оборачивалась в `Json` вручную.

## Альтернативы

- Явно возвращать `Json<Dto>` в каждом хендлере.
- Реализовать `IntoResponse` у HTTP DTO в `responses.rs` по образцу камер.

## Решение

Указанные хендлеры возвращают DTO или пару `(StatusCode, DTO)`. `IntoResponse` делегирует сериализацию Axum `Json`. Обёртка `Json` для входных тел остаётся экстрактором.

## Последствия

Преобразование вынесено из хендлеров. JSON, `Content-Type` и статусы этих маршрутов совпадают с прежними. Для DTO, которые всегда отдаются в JSON, `responses.rs` теперь зависит от HTTP-слоя Axum.

## Связанные материалы

[Образец камер](../src/features/cameras/responses.rs) · [Ответы users](../src/features/users/responses.rs) · [Ответы partners](../src/features/partners/responses.rs) · [Ответы zones](../src/features/zones/responses.rs)
