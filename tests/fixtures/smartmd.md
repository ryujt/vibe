---
title: Atlas SmartMD
author: Vibe QA
---

# Atlas fixture

::: warning title="검토 안내"
**Fixture emphasis** and `literal`.
:::

::: figure caption="Atlas marker caption"
![Atlas marker](assets/marker.svg){width=40%}
:::

{caption="Figure {n}. Atlas outcome"}

{table columns=[{title="Stage" align=left width=40%},{title="Outcome" align=right width=60%}]}
| Before | After |
| --- | --- |
| Open | Ready |

```jobflow
Scope: Atlas
Orchestrator: User
Object: User, Store
User.submit --> Store.accept
Store.accept --> User.complete
```

```state
<s> --> Waiting
Waiting --> <Submit> : Send
<Submit> --> Ready : Approved
Ready --> <e> : Done
```

```navigation
Login --> `credentials` : Submit
`credentials` --> (/login)
(/login) --> Account : Success
```

```layout
Atlas V Header, Body, Footer
Body > Menu:25, List:75
```

```mermaid
sequenceDiagram
participant A as Reader
participant B as App
A->>B: Review
B-->>A: Ready
```

````text
```jobflow
Scope: LiteralExample
```
````

<script type="application/json">{"inert":true}</script>
<iframe title="inert frame"></iframe>
<button onclick="">inert control</button>
[Scheme fixture](javascript:)

![Outside fixture](../../outside.svg)
