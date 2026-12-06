suppressPackageStartupMessages({
  library(data.table)
  library(jsonlite)
})

all_files <- list.files(
  "results",
  pattern = "\\.json$",
  full.names = TRUE
)

repos_raw <- Sys.getenv("TEST_REPOS")
repo_lines <- strsplit(repos_raw, "\n")[[1]]
repo_lines <- trimws(repo_lines)
repo_lines <- repo_lines[repo_lines != ""]

# Parse the repo list. Comment lines (e.g. "# packages", "# other") act as
# category markers: every repo listed below such a line belongs to that
# category, which is later used to group results under a subheader.
repo_names <- character(0)
repo_shas <- character(0)
repo_categories <- character(0)
current_category <- NA_character_

for (line in repo_lines) {
  if (startsWith(line, "#")) {
    marker <- trimws(sub("^#+", "", line))
    current_category <- if (grepl("package", marker, ignore.case = TRUE)) {
      "Packages"
    } else {
      "Other repos"
    }
    next
  }
  parts <- strsplit(line, "@")[[1]]
  repo_names <- c(repo_names, trimws(parts[1]))
  repo_shas <- c(repo_shas, trimws(parts[2]))
  repo_categories <- c(repo_categories, current_category)
}

total_new <- 0
total_deleted <- 0
body <- character(0)
last_printed_category <- NULL

for (i in seq_along(repo_names)) {
  repos <- repo_names[i]
  repos_sha <- repo_shas[i]
  category <- repo_categories[i]

  message("Processing results of ", repos)
  base_results_json <- jsonlite::read_json(paste0(
    "results/",
    gsub("/", "_", repos),
    "_base.json"
  ))[["diagnostics"]]
  pr_results_json <- jsonlite::read_json(paste0(
    "results/",
    gsub("/", "_", repos),
    "_pr.json"
  ))[["diagnostics"]]

  base_results <- lapply(base_results_json, \(x) {
    data.table(
      name = x$message$name,
      body = x$message$body,
      filename = x$filename,
      row = x$location$row,
      column = x$location$column
    )
  }) |>
    rbindlist()

  pr_results <- lapply(pr_results_json, \(x) {
    data.table(
      name = x$message$name,
      body = x$message$body,
      filename = x$filename,
      row = x$location$row,
      column = x$location$column
    )
  }) |>
    rbindlist()

  if (identical(dim(base_results), c(0L, 0L))) {
    base_results <- data.table(
      name = character(0),
      body = character(0),
      filename = character(0),
      row = integer(0),
      column = integer(0)
    )
  }

  if (identical(dim(pr_results), c(0L, 0L))) {
    pr_results <- data.table(
      name = character(0),
      body = character(0),
      filename = character(0),
      row = integer(0),
      column = integer(0)
    )
  }

  new_lints <- pr_results[!base_results, on = .(name, filename, row, column)]
  deleted_lints <- base_results[
    !pr_results,
    on = .(name, filename, row, column)
  ]

  if (nrow(new_lints) == 0 && nrow(deleted_lints) == 0) {
    next
  }

  total_new <- total_new + nrow(new_lints)
  total_deleted <- total_deleted + nrow(deleted_lints)

  # Add a category subheader the first time a repo with changes shows up in
  # that category. It is attached to the repo block so that truncation below
  # never leaves an orphan subheader.
  category_header <- ""
  if (!is.na(category) && !identical(last_printed_category, category)) {
    category_header <- paste0("## ", category, "\n\n")
    last_printed_category <- category
  }

  msg_header <- paste0(
    "<details><summary><a href=\"https://github.com/",
    repos,
    "/tree/",
    repos_sha,
    "\">",
    repos,
    "</a>: +",
    nrow(new_lints),
    " -",
    nrow(deleted_lints),
    " violations</summary>\n\n"
  )

  msg_new_violations <- if (nrow(new_lints) > 0) {
    new_lints <- head(new_lints, 50)
    paste0(
      "<br>\nNew violations (first 50):<pre>",
      paste0(
        "<a href=\"https://github.com/",
        repos,
        "/tree/",
        repos_sha,
        "/",
        new_lints$filename,
        "#L",
        new_lints$row,
        "\">",
        new_lints$filename,
        "[",
        new_lints$row,
        ":",
        new_lints$column,
        "]",
        "</a>: ",
        new_lints$name,
        " -- ",
        new_lints$body,
        collapse = "\n"
      ),
      "</pre>"
    )
  } else {
    ""
  }
  msg_old_violations <- if (nrow(deleted_lints) > 0) {
    deleted_lints <- head(deleted_lints, 50)
    paste0(
      "<br>\nViolations removed (first 50):<pre>",
      paste0(
        "<a href=\"https://github.com/",
        repos,
        "/tree/",
        repos_sha,
        "/",
        deleted_lints$filename,
        "#L",
        deleted_lints$row,
        "\">",
        deleted_lints$filename,
        "[",
        deleted_lints$row,
        ":",
        deleted_lints$column,
        "]",
        "</a>: ",
        deleted_lints$name,
        " -- ",
        deleted_lints$body,
        collapse = "\n"
      ),
      "</pre>"
    )
  } else {
    ""
  }

  msg_bottom <- "</details>\n\n"

  body <- c(
    body,
    paste0(
      category_header,
      msg_header,
      msg_new_violations,
      msg_old_violations,
      msg_bottom
    )
  )
}

cat("# Ecosystem results\n\n", file = "lint_comparison.md")

if (length(body) == 0) {
  cat(
    "✅ No new or removed violations\n",
    file = "lint_comparison.md",
    append = TRUE
  )
} else {
  cat(
    paste0(
      total_new,
      " violations added, ",
      total_deleted,
      " violations removed\n\n"
    ),
    file = "lint_comparison.md",
    append = TRUE
  )
  # GitHub rejects comments longer than 65536 characters, which makes the
  # comment workflow fail. Drop whole repo blocks (to keep the HTML valid) and
  # leave some margin for the header and the tag added by the comment action.
  n_kept <- sum(cumsum(nchar(body)) <= 60000)
  if (n_kept < length(body)) {
    cat(
      paste0(
        "> [!WARNING]\n> The output below was truncated to fit GitHub's ",
        "comment size limit: results for ",
        length(body) - n_kept,
        " repo(s) are not shown.\n\n"
      ),
      file = "lint_comparison.md",
      append = TRUE
    )
    body <- head(body, n_kept)
  }
  cat(paste(body, collapse = ""), file = "lint_comparison.md", append = TRUE)
}
