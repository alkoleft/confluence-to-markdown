# confluence-to-markdown

`confluence-to-markdown` экспортирует материалы Atlassian Confluence в Markdown:
для локального архива документации, статических сайтов, баз знаний, заметок и
автоматизированных резервных копий.

Проект предоставляет неинтерактивную CLI-утилиту и Rust-библиотеку. Он умеет
выгружать отдельные страницы, деревья страниц и целые пространства, сохранять
полезные метаданные Confluence, скачивать вложения и преобразовывать типовые
элементы внутреннего HTML-формата Confluence в Markdown.

## Возможности

- Экспорт одной или нескольких страниц Confluence по URL.
- Экспорт страницы вместе со всеми дочерними страницами.
- Экспорт всех страниц пространства Confluence.
- Поддержка Confluence Cloud и распространенных URL Server/Data Center.
- Аутентификация через имя пользователя и API token, bearer PAT или вход через
  сессию.
- Преобразование Confluence storage HTML в Markdown: таблицы, панели, статусы,
  ссылки, изображения, PlantUML, ссылки на экспортированные draw.io-файлы,
  include-макросы, свойства страниц, YAML front matter и sidecar-файлы
  комментариев.
- Скачивание связанных вложений и переписывание ссылок на экспортированные
  файлы.
- Инкрементальный экспорт через `.confluence-markdown-exporter.lock`: неизменные
  страницы, вложения и sidecar-файлы комментариев можно пропускать при
  повторных запусках.
- Настройка путей вывода, путей вложений, метаданных, стиля ссылок,
  комментариев, логирования и сетевого поведения через CLI-флаги, переменные
  окружения или JSON-конфиг.

## Установка

Из корня репозитория:

```sh
cargo install --path .
```

Установленный бинарный файл называется `confluence-to-markdown`.

## Быстрый старт

Экспорт одной страницы:

```sh
confluence-to-markdown \
  --output ./export \
  pages https://company.atlassian.net/wiki/spaces/DOC/pages/123456/Page+Title
```

Экспорт дерева страниц:

```sh
confluence-to-markdown pages-with-descendants \
  https://company.atlassian.net/wiki/spaces/DOC/pages/123456/Page+Title
```

Экспорт пространства:

```sh
confluence-to-markdown spaces \
  https://company.atlassian.net/wiki/spaces/DOC
```

Также доступны алиасы в единственном числе: `page`, `page-with-descendants` и
`space`.

## Аутентификация

Для Confluence Cloud используйте username и API token:

```sh
export CME_AUTH__CONFLUENCE__USERNAME="user@example.com"
export CME_AUTH__CONFLUENCE__API_TOKEN="..."
```

Для доступа через PAT:

```sh
export CME_AUTH__CONFLUENCE__PAT="..."
```

Для Server/Data Center, где нужен вход через браузерную сессию:

```sh
export CME_AUTH__CONFLUENCE__USERNAME="user@example.com"
export CME_AUTH__CONFLUENCE__PASSWORD="..."
export CME_AUTH__CONFLUENCE__SESSION_LOGIN=true
```

Сессионные cookie живут только в текущем процессе и не записываются в конфиг.

URL-специфичные учетные данные можно сохранить в конфиге:

```sh
confluence-to-markdown config set \
  auth.confluence.https://confluence.company.com.username=user@example.com \
  auth.confluence.https://confluence.company.com.api_token=...
```

## Вывод файлов

По умолчанию страницы записываются в текущий каталог по шаблону:

```text
{space_key}/{page_title}.md
```

Часто используемые настройки вывода:

```sh
confluence-to-markdown config set export.output_path=./export
confluence-to-markdown config set 'export.page_path={space_key}/{ancestor_titles}/{page_title}.md'
confluence-to-markdown config set 'export.attachment_path={space_name}/attachments/{attachment_file_id}{attachment_extension}'
```

Экспортер автоматически создает родительские каталоги, очищает небезопасные
сегменты путей, записывает Markdown-файлы и сохраняет в lockfile состояние
страниц, выбранных вложений, sidecar-файлов комментариев и служебных
метаданных рендеринга.

## Конфигурация

Конфигурация читается из платформенного config-файла, затем переопределяется
переменными окружения и CLI-флагами. CLI-флаги имеют наивысший приоритет.

Полезные команды:

```sh
confluence-to-markdown config path
confluence-to-markdown config list
confluence-to-markdown config list --format json
confluence-to-markdown config get export.output_path
confluence-to-markdown config reset export --yes
```

Полезные переменные окружения:

```sh
CME_CONFIG_PATH=/path/to/app_data.json
CME_EXPORT__OUTPUT_PATH=./export
CME_EXPORT__ATTACHMENTS_EXPORT=referenced
CME_EXPORT__COMMENTS_EXPORT=all
CME_EXPORT__SKIP_UNCHANGED=true
CME_CONNECTION_CONFIG__VERIFY_SSL=true
```

## Разработка

Перед отправкой Rust-изменений запустите основные проверки:

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets --all-features
```

Набор `tests/parity` фиксирует поведение, перенесенное из тестов исходного
Python-экспортера. OpenSpec-артефакты в `openspec/changes/` описывают
реализованный объем проекта и работу по совместимости.
