# ADR-0292: What describes the model is a model variable

**Status:** accepted (2026-12-23) · **Spec:** ECA-033 to ECA-051 (T14.27) · **Amends:** ADR-0182, ADR-0186

## Context

A model variable is stored with the model and applies to everyone who uses it (ECA-033). The catalogue held six. About
fifty more of the spec's variables were user settings: the names of the parameters the generators read, the prefix of
property parameters, the macro and image folders, the parts data tables. The same model then generated different
projects for two users, and a job worker, which has its own settings, produced a third result.

## Decision

* **What describes the model is a model variable; what describes the user, the computer or the installation is a
  setting.** Parameter names, units, prefixes, replacement texts, checks and folders relative to the resource root move
  to the model. The resource root itself, the connection, the open model, the XSLT processor, logs, the perspective and
  the preferences of the workbench stay settings.
* **One catalogue**, `config_model_vars::VARIABLES`. The properties of the model root, the editor's tree, the `.mdv` file
  and the generators all read it. There is no setting behind a variable and no order of precedence between the two.
* **Without an open model a variable has its default**, so code that only reads needs no special case.
* **Replace tokens of PLC blocks are variables** (`M8B_`, `_M8E` by default): a block library written with other tokens
  is a property of the model that uses it.
* **Secrets are not variables.** A model is passed on; the password of a parts database comes from the environment.
* **No variables without a feature.** The spec's groups for office documents and vendor-specific PLC families have none
  here, because the program has no office document discipline and exchanges PLC data in one neutral form.

## Alternatives considered

* **Keep the settings and let a variable override them.** Every reader would need the rule, and a model would still
  behave differently where its author forgot to set a variable.
* **Company settings.** They are the same for all models, which the resource folders and parameter names are not.

## Consequences

* A value set in the preferences before this change is not carried over: set it once in the model, or import an `.mdv`
  file.
* The model variables are saved by a commit on the model, so they can be undone, and a read-only model refuses them.
