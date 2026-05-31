Abaixo está uma especificação de produto e arquitetura ponta a ponta para transformar sua planilha financeira em um app inteligente em Rust, com ledger double-entry, event sourcing, shadow planning, rollback, consultor LLM e canais pessoais como Telegram/WhatsApp/Discord.

Usei como base a estrutura real da planilha enviada, que contém as abas: Dashboard, Parametros, Lancamentos, Fluxo_Diario, Fluxo_Mensal, Eventos_Cenarios, Checklist_Acoes e Como_Ler.

⸻

1. Visão do Produto

Nome conceitual

Gabriel Finance OS
Um sistema pessoal de finanças baseado em contabilidade real, planejamento estratégico e inteligência artificial contextual.

Proposta

Transformar a planilha financeira em um sistema operacional financeiro pessoal, onde:

1. Toda movimentação financeira é registrada em double-entry ledger.
2. Planejamentos futuros são versionados e nunca apagados.
3. A IA atua como consultor financeiro estratégico, não apenas como chatbot.
4. Cenários futuros podem ser simulados, alterados, aprovados, descartados ou revertidos.
5. O sistema preserva histórico de decisões, mudanças, intenções, erros e correções.
6. O usuário pode operar por app, API, CLI ou bots pessoais.

Problema atual

A planilha já funciona como um motor financeiro semi-manual, mas possui limitações:

Limitação atual	Evolução no app
Fórmulas frágeis	Regras de domínio em Rust
Histórico de mudanças textual	Event sourcing
Planejamento futuro editável sem rastro formal	Shadow ledger + branches
Cenários manuais	Motor de simulação
IA sem acesso estruturado	Tool calling com contexto financeiro
Risco de erro humano	Invariantes e validações fortes
Difícil rollback	Snapshots e reversão de eventos futuros

⸻

2. Objetivo do Produto

Construir um app que responda perguntas como:

“Posso comprar um notebook de R$ 4.000 em agosto sem comprometer JVeiga, Caixa, ContaDev e reserva?”

“Se eu fizer a viagem ao Rio em junho, qual obrigação quebra primeiro?”

“Qual é o melhor plano para quitar dívidas PF, manter reserva e ainda liberar R$ 1.000 para lazer?”

“O que mudou entre o planejamento v6 e o cenário atual?”

“Quais decisões a IA sugeriu, quais eu aprovei e quais descartei?”

⸻

3. Princípios de Produto

3.1 Ledger é a verdade financeira

O sistema não deve tratar dinheiro como uma tabela de entradas e saídas. Deve tratar como um ledger contábil, onde cada transação possui pelo menos duas pernas:

Débito: Caixa / Banco
Crédito: Receita PJ

ou

Débito: Despesa Transporte
Crédito: Caixa / Banco

Isso garante consistência matemática, auditoria e reconstrução histórica.

3.2 O passado realizado é imutável

Movimentos realizados e vencidos não podem ser editados diretamente.

Se houve erro no passado, o sistema cria:

Lançamento original
+ Lançamento de estorno
+ Novo lançamento corrigido

3.3 O futuro é mutável, mas nunca esquecido

Planejamentos futuros podem mudar frequentemente, mas cada mudança deve gerar um evento histórico.

Exemplo:

Evento 1: Viagem Rio criada em R$ 950
Evento 2: Viagem Rio reduzida para R$ 550
Evento 3: Viagem Rio marcada como Condicionado
Evento 4: Viagem Rio descartada do fluxo principal

A IA deve conseguir enxergar essa trajetória.

3.4 IA não escreve direto no financeiro real

A IA não deve alterar o ledger principal sem controle.

Fluxo seguro:

IA sugere → cria shadow scenario → simula → explica impacto → usuário aprova → merge no plano principal

3.5 Regras financeiras são código, não prompt

A IA pode interpretar, sugerir e explicar.
Mas quem decide se algo é permitido é o backend Rust.

⸻

4. Domínio de Negócio

4.1 Entidades principais

Pessoa / Workspace

Representa o ambiente financeiro do usuário.

Workspace: Gabriel
Moeda padrão: BRL
Fuso: America/Sao_Paulo
Modo: pessoal + PJ

⸻

4.2 Chart of Accounts

Plano de contas contábil.

Assets — Ativos

Conta	Exemplo
Caixa disponível	Saldo livre
Conta bancária PF	Banco principal
Conta bancária PJ	Conta empresa
Contas a receber	NF emitida ainda não paga
Reserva financeira	CDB, Tesouro, caixa protegido

Liabilities — Passivos

Conta	Exemplo
JVeiga	Acordo construtora
Financiamento Caixa	Parcelas pendentes
DAS a recolher	Imposto PJ
INSS a recolher	INSS sobre pró-labore
ContaDev a pagar	Contabilidade
Dívidas PF	Bradesco, Recovery, Claro, Nubank

Income — Receitas

Conta	Exemplo
Receita PJ bruta	Contrato R$ 14.000
Receita PF Hotel	R$ 680/semana
Empréstimos recebidos	Amigo/certificado

Expenses — Despesas

Conta	Exemplo
Transporte	Ônibus, Uber, 99
Alimentação	Marmita, rua, iFood
Aluguel	R$ 1.000
Lazer	Shows, viagens
Operacional PJ	Certificado, ContaDev
Vestuário profissional	Guarda-roupa coordenação

Equity — Patrimônio

Conta	Exemplo
Patrimônio inicial	Saldo inicial
Resultado acumulado	Sobra acumulada
Reserva alvo	Meta de R$ 30.000

⸻

5. Regras de Negócio

5.1 Regra de Ouro do Caixa

Regra herdada da aba Como_Ler:

Nenhuma saída é válida sem fonte de caixa anterior ou entrada no mesmo dia.

No app:

Uma saída confirmada não pode deixar o saldo acumulado negativo,
exceto se for explicitamente classificada como dívida, atraso controlado
ou passivo renegociado.

Comportamento

Caso	Ação
Saída realizada com saldo suficiente	Permite
Saída prevista sem saldo	Bloqueia ou reclassifica
Saída condicionada	Não entra no fluxo base
Saída estratégica atrasável	Entra em cenário alternativo
Saída crítica sem caixa	Gera alerta máximo

⸻

5.2 Status financeiros

A planilha já separa status que entram ou não no fluxo. No app, isso vira regra formal.

Entram no fluxo base

Status	Significado
realizado	Já aconteceu
previsto	Confirmado, entra na projeção
programado	Tem data e intenção
planejado	Aprovado, mesmo com data aproximada
estimado	Valor aproximado, mas considerado
recorrente	Obrigação fixa

Não entram no fluxo base

Status	Significado
condicionado	Só entra se não comprometer obrigações
a_negociar	Depende de acordo
em_aberto_estrategico	Atraso controlado
rascunho_ia	Criado pela IA, não aprovado
shadow_only	Existe apenas em simulação

⸻

5.3 Prioridade financeira

Prioridade	Exemplos	Regra
Crítica	JVeiga, Caixa, NF, impostos	Não pode ser sacrificada sem alerta explícito
Alta	Transporte, alimentação, aluguel	Pode ser otimizada, mas não removida
Média	Dívidas menores, ContaDev anual	Pode ser renegociada
Baixa	Lazer, iFood, eventos	Primeira camada de corte
Estratégica	Prodigen, gadget, reserva	Avaliada por cenário

⸻

5.4 Automação tributária PJ

Ao registrar receita PJ bruta:

Receita PJ bruta: R$ 14.000
DAS: 6%
Pró-labore Fator R: 28%
INSS sobre pró-labore: 11%
ContaDev mensal: R$ 249,90

O sistema deve gerar automaticamente:

Débito: Contas a receber PJ
Crédito: Receita PJ bruta
Débito: Despesa DAS
Crédito: DAS a recolher
Débito: Distribuição pró-labore
Crédito: Pró-labore a pagar
Débito: Despesa INSS
Crédito: INSS a recolher

E projetar o líquido disponível.

⸻

5.5 Margem flexível

Na planilha, a margem flexível é o que sobra após despesas fixas.

No app:

margem_flexivel =
receita_liquida_previsivel
- despesas_fixas_comprometidas
- obrigações_críticas
- reserva_minima_planejada

Ela deve ser usada para:

Uso	Exemplo
Lazer	Shows, eventos
Prodigen	Infra, design, ferramentas
Hardware	Notebook, celular, gadgets
Vestuário	Guarda-roupa coordenação
Investimentos	CDB, LCA, Tesouro
Reserva	Meta R$ 30.000

⸻

5.6 Motor de cenários

Cenários devem responder:

fecha?
aperta?
quebra?
qual obrigação quebra?
qual corte resolve?
qual data fica crítica?
qual saldo mínimo?

Estados de cenário

Estado	Significado
draft	Criado, ainda não validado
simulated	Calculado
risky	Gera risco
approved	Aprovado pelo usuário
merged	Aplicado no plano principal
discarded	Descartado, mas preservado
rolled_back	Revertido

⸻

6. Event Sourcing e Shadow Ledger

6.1 Conceito

O sistema não deve salvar apenas o estado atual.
Deve salvar eventos.

Exemplo:

{
  "event_type": "payment_rescheduled",
  "entity": "ContaDev julho",
  "old_date": "2026-07-15",
  "new_date": "2026-07-20",
  "author": "llm_agent",
  "reason": "Preservar saldo mínimo antes da entrada JVeiga 2/2"
}

6.2 Tipos de evento

Evento	Descrição
transaction_created	Lançamento criado
transaction_updated	Lançamento futuro alterado
transaction_status_changed	Status alterado
transaction_cancelled	Lançamento futuro cancelado
transaction_realized	Movimento confirmado
transaction_reversed	Estorno criado
scenario_created	Cenário criado
scenario_simulated	Cenário calculado
scenario_merged	Cenário aplicado
scenario_discarded	Cenário descartado
snapshot_created	Snapshot gerado
llm_suggestion_created	Sugestão da IA registrada
llm_action_approved	Ação da IA aprovada
llm_action_rejected	Ação rejeitada

⸻

6.3 Bitemporalidade

Cada lançamento deve ter dois tempos.

Campo	Significado
valid_date	Data em que a transação impacta o mundo real
recorded_at	Data em que foi registrada no sistema
effective_from	A partir de quando essa versão vale
effective_to	Até quando essa versão vale
created_by	Usuário, importador, IA, bot
source	Planilha, API, Telegram, WhatsApp, app

Isso permite perguntas como:

“O que eu acreditava que aconteceria em julho no dia 23/05/2026?”

ou

“Como o planejamento mudou depois que a viagem Rio foi reclassificada?”

⸻

6.4 Regra de rollback

Permitido

Rollback de:

lançamentos futuros
cenários não vencidos
sugestões da IA
projeções
mudanças em status não realizado

Proibido

Rollback direto de:

lançamento realizado
movimento vencido e confirmado
entrada de ledger fechada
movimento conciliado

Para corrigir passado

Usar estorno:

Original: Despesa Transporte R$ 100
Estorno: Receita de correção Transporte R$ 100
Novo: Despesa Transporte R$ 80

⸻

7. Consultor Financeiro com LLM

7.1 Papel da IA

A IA deve funcionar como:

1. Consultor financeiro pessoal.
2. Analista de fluxo de caixa.
3. Simulador de cenários.
4. Auditor de inconsistências.
5. Explicador das decisões.
6. Agente operacional controlado.

A IA não deve ser fonte da verdade.
Ela interpreta dados e chama ferramentas do backend.

OpenAI suporta function calling para conectar modelos a ferramentas e sistemas externos, o que encaixa bem no desenho de um agente que consulta saldo, simula cenários e propõe alterações sem controlar diretamente o banco.  ￼

⸻

7.2 Contexto injetado no prompt

A cada conversa, o backend monta um contexto estruturado:

{
  "current_month": "2026-06",
  "cash_status": "APERTO",
  "available_cash_today": 1076.33,
  "minimum_daily_balance_next_30_days": 251.33,
  "critical_obligations": [
    "JVeiga entrada 1/2 - R$ 4.700 - 20/06/2026",
    "ContaDev junho - R$ 249,90 - 15/06/2026"
  ],
  "flexible_margin": 0,
  "risk_notes": [
    "Junho consome quase todo caixa",
    "Viagem Rio está condicionada e fora do fluxo"
  ],
  "recent_plan_changes": [
    "ContaDev corrigido para R$ 249,90",
    "Viagem Rio reduzida para R$ 550 e marcada como condicionada",
    "Hotel semanas 6-7 adicionadas para evitar saldo negativo"
  ]
}

⸻

7.3 Ferramentas da IA

Ferramentas de leitura

get_current_cash_position()
get_monthly_projection(month)
get_daily_cashflow(start_date, end_date)
get_critical_obligations(days)
get_recent_plan_changes(limit)
get_budget_by_category(category)

Ferramentas de simulação

simulate_expense(name, amount, date, category)
simulate_income(name, amount, date)
simulate_reschedule(transaction_id, new_date)
simulate_cut(category, amount)
simulate_scenario(events[])

Ferramentas de escrita controlada

propose_transaction_change()
create_shadow_scenario()
approve_scenario()
discard_scenario()
merge_scenario()
rollback_future_changes()

Ferramentas operacionais

mark_transaction_as_paid()
mark_income_as_received()
create_checklist_action()
snooze_action()
classify_bank_transaction()

⸻

7.4 Exemplo de interação

Usuário:

“Paguei a ContaDev hoje.”

Fluxo:

1. Bot recebe mensagem.
2. LLM identifica intenção.
3. Backend busca ContaDev pendente.
4. Backend valida data, valor, saldo e status.
5. IA chama mark_transaction_as_paid.
6. Sistema gera evento transaction_realized.
7. Ledger cria lançamento double-entry.
8. IA responde com impacto no caixa.

Resposta esperada:

“ContaDev de R$ 249,90 marcada como realizada. O saldo projetado de junho caiu para R$ X. A obrigação crítica mais próxima continua sendo JVeiga 1/2 em 20/06.”

⸻

8. Stack Tecnológica Recomendada

8.1 Linguagem

Rust

Justificativa:

Critério	Por que Rust
Precisão financeira	Tipos fortes e controle rigoroso
Segurança	Evita classes comuns de erro de memória
Performance	Bom para projeções, simulações e recomputação
Concorrência	Excelente para API + bots + jobs
Produto pessoal evolutivo	Permite CLI, backend, desktop e workers

Rust é uma linguagem focada em confiabilidade e eficiência, sem runtime pesado ou garbage collector, o que combina com um core financeiro que deve ser previsível e seguro.  ￼

⸻

8.2 Backend API

Recomendação principal: axum

Axum é uma biblioteca HTTP do ecossistema Tokio focada em ergonomia e modularidade.  ￼

Use:

axum
tokio
tower
tower-http
serde
serde_json
tracing

Tokio é o runtime assíncrono do Rust para aplicações de rede, timers, I/O e tarefas concorrentes, adequado para rodar API, bots e workers.  ￼

⸻

8.3 Banco de dados

PostgreSQL

Justificativa:

Necessidade	PostgreSQL
Transações ACID	Sim
Consistência ledger	Sim
Consultas temporais	Sim
JSON estruturado	Sim
Índices fortes	Sim
Auditoria	Sim
Projeções e views	Sim

Acesso em Rust: sqlx

SQLx é uma crate async para Rust com suporte a PostgreSQL, MySQL, MariaDB e SQLite, incluindo queries verificáveis em tempo de compilação quando configuradas para isso.  ￼

Recomendação:

sqlx + migrations + PostgreSQL

Evitaria ORM pesado no começo, porque o domínio financeiro exige SQL explícito, previsível e auditável.

⸻

8.4 Dinheiro e precisão decimal

Usar:

rust_decimal

Regra absoluta:

Nunca usar f32/f64 para dinheiro.

Valores monetários devem ser:

Decimal

ou armazenados como:

integer cents

Minha recomendação: usar integer cents no banco e Decimal no domínio.

⸻

8.5 Event sourcing / CQRS

Opções:

Opção	Uso
Implementação própria	Mais controle, recomendada para MVP
cqrs-es	Boa opção se quiser framework
esrs	Alternativa opinativa

A crate cqrs-es é documentada como framework leve para CQRS e event sourcing, separando modelos de escrita e leitura com eventos como fonte de verdade.  ￼

Minha recomendação prática:

MVP: implementar event store próprio em PostgreSQL.
Depois: avaliar cqrs-es se o domínio crescer.

Motivo: seu domínio é altamente personalizado, com shadow planning, rollback seletivo, bitemporalidade e regras pessoais. Um framework pode acelerar, mas também pode limitar.

⸻

8.6 LLM

OpenAI

Uso:

consultor principal
function calling
respostas estruturadas
análise contextual

OpenRouter

Uso:

roteamento de modelos
modelos alternativos
fallback
comparação custo/qualidade

Implementação Rust

Opções:

async-openai
reqwest manual
serde_json

Minha recomendação:

Criar uma abstraction layer própria:
trait LlmProvider

Exemplo conceitual:

#[async_trait]
pub trait LlmProvider {
    async fn complete(&self, request: LlmRequest) -> Result<LlmResponse>;
}

Implementações:

OpenAiProvider
OpenRouterProvider
MockProvider
LocalProvider futuro

⸻

8.7 Bots

Canal	Stack
Telegram	teloxide
Discord	serenity ou poise
WhatsApp	n8n + Evolution API ou API oficial Meta
CLI	clap
Desktop	Tauri
Web	React/Vue/Svelte consumindo API

Recomendação de fase:

Fase 1: API + CLI
Fase 2: Telegram
Fase 3: Tauri/Web
Fase 4: WhatsApp

Motivo: Telegram é mais simples para PoC; WhatsApp tem maior valor pessoal, mas mais fricção operacional.

⸻

9. Arquitetura Geral

┌────────────────────────────┐
│        Interfaces           │
│ Web / Tauri / CLI / Bots    │
└─────────────┬──────────────┘
              │
┌─────────────▼──────────────┐
│          API Axum           │
│ Auth / Routes / Middleware  │
└─────────────┬──────────────┘
              │
┌─────────────▼──────────────┐
│     Application Services    │
│ Commands / Queries / Usecases│
└─────────────┬──────────────┘
              │
┌─────────────▼──────────────┐
│        Domain Core          │
│ Ledger / Rules / Scenarios  │
└─────────────┬──────────────┘
              │
┌─────────────▼──────────────┐
│      Event Store + DB       │
│ PostgreSQL / Projections    │
└─────────────┬──────────────┘
              │
┌─────────────▼──────────────┐
│       AI Orchestrator       │
│ Tools / Context / Providers │
└────────────────────────────┘

⸻

10. Modelagem de Dados

10.1 Tabela accounts

accounts (
  id uuid primary key,
  workspace_id uuid not null,
  code text not null,
  name text not null,
  type account_type not null,
  parent_id uuid null,
  currency text not null default 'BRL',
  is_active boolean not null default true,
  created_at timestamptz not null
)

Enum:

asset
liability
income
expense
equity

⸻

10.2 Tabela transactions

Representa a transação de negócio.

transactions (
  id uuid primary key,
  workspace_id uuid not null,
  title text not null,
  description text null,
  category text not null,
  status transaction_status not null,
  priority priority_level not null,
  valid_date date not null,
  due_date date null,
  realized_at timestamptz null,
  source transaction_source not null,
  created_by actor_type not null,
  scenario_id uuid null,
  parent_transaction_id uuid null,
  metadata jsonb not null default '{}',
  created_at timestamptz not null,
  updated_at timestamptz not null
)

⸻

10.3 Tabela ledger_entries

Representa as pernas contábeis.

ledger_entries (
  id uuid primary key,
  transaction_id uuid not null references transactions(id),
  account_id uuid not null references accounts(id),
  direction ledger_direction not null,
  amount_cents bigint not null,
  currency text not null default 'BRL',
  memo text null,
  created_at timestamptz not null
)

Enum:

debit
credit

Invariante:

sum(debits) == sum(credits)

⸻

10.4 Tabela event_store

Fonte de verdade histórica.

event_store (
  id uuid primary key,
  workspace_id uuid not null,
  aggregate_id uuid not null,
  aggregate_type text not null,
  event_type text not null,
  event_version int not null,
  payload jsonb not null,
  metadata jsonb not null,
  actor_type actor_type not null,
  actor_id text null,
  scenario_id uuid null,
  causation_id uuid null,
  correlation_id uuid null,
  valid_date date null,
  recorded_at timestamptz not null
)

⸻

10.5 Tabela scenarios

scenarios (
  id uuid primary key,
  workspace_id uuid not null,
  name text not null,
  description text null,
  status scenario_status not null,
  base_snapshot_id uuid null,
  created_by actor_type not null,
  created_at timestamptz not null,
  merged_at timestamptz null,
  discarded_at timestamptz null
)

⸻

10.6 Tabela snapshots

snapshots (
  id uuid primary key,
  workspace_id uuid not null,
  name text not null,
  snapshot_type snapshot_type not null,
  period_start date null,
  period_end date null,
  state jsonb not null,
  hash text not null,
  created_at timestamptz not null,
  created_by actor_type not null
)

Tipos:

monthly_close
manual_checkpoint
before_llm_merge
import_checkpoint

⸻

10.7 Tabela cashflow_daily_projection

Read model gerado.

cashflow_daily_projection (
  workspace_id uuid not null,
  scenario_id uuid null,
  date date not null,
  inflow_cents bigint not null,
  outflow_cents bigint not null,
  daily_balance_cents bigint not null,
  accumulated_balance_cents bigint not null,
  status cash_status not null,
  notes jsonb not null,
  calculated_at timestamptz not null
)

⸻

10.8 Tabela cashflow_monthly_projection

cashflow_monthly_projection (
  workspace_id uuid not null,
  scenario_id uuid null,
  month date not null,
  inflow_cents bigint not null,
  outflow_cents bigint not null,
  monthly_balance_cents bigint not null,
  accumulated_balance_cents bigint not null,
  reserve_cents bigint not null,
  flexible_margin_cents bigint not null,
  status cash_status not null,
  notes text null,
  calculated_at timestamptz not null
)

⸻

10.9 Tabela llm_interactions

llm_interactions (
  id uuid primary key,
  workspace_id uuid not null,
  provider text not null,
  model text not null,
  user_message text not null,
  system_context jsonb not null,
  tool_calls jsonb not null,
  response text not null,
  input_tokens int null,
  output_tokens int null,
  cost_estimate_cents bigint null,
  created_at timestamptz not null
)

⸻

11. API — Rotas

11.1 Health

GET /health
GET /version

⸻

11.2 Accounts

GET    /api/accounts
POST   /api/accounts
GET    /api/accounts/:id
PATCH  /api/accounts/:id
DELETE /api/accounts/:id

⸻

11.3 Transactions

GET    /api/transactions
POST   /api/transactions
GET    /api/transactions/:id
PATCH  /api/transactions/:id
POST   /api/transactions/:id/realize
POST   /api/transactions/:id/reverse
POST   /api/transactions/:id/reschedule
POST   /api/transactions/:id/change-status

Exemplo POST /api/transactions

{
  "title": "ContaDev julho",
  "category": "Operacional PJ",
  "status": "previsto",
  "priority": "alta",
  "valid_date": "2026-07-15",
  "entries": [
    {
      "account": "expenses.operational.contadev",
      "direction": "debit",
      "amount_cents": 24990
    },
    {
      "account": "assets.cash",
      "direction": "credit",
      "amount_cents": 24990
    }
  ]
}

⸻

11.4 Ledger

GET /api/ledger
GET /api/ledger/balance
GET /api/ledger/trial-balance
GET /api/ledger/accounts/:id/entries

⸻

11.5 Cashflow

GET /api/cashflow/daily?start=2026-06-01&end=2026-07-31
GET /api/cashflow/monthly?start=2026-05&end=2027-05
GET /api/cashflow/status
GET /api/cashflow/min-balance

⸻

11.6 Scenarios

POST   /api/scenarios
GET    /api/scenarios
GET    /api/scenarios/:id
POST   /api/scenarios/:id/simulate
POST   /api/scenarios/:id/merge
POST   /api/scenarios/:id/discard
POST   /api/scenarios/:id/rollback

Exemplo POST /api/scenarios/:id/simulate

{
  "events": [
    {
      "type": "expense",
      "title": "Notebook novo",
      "amount_cents": 400000,
      "date": "2026-08-10",
      "category": "Hardware"
    }
  ]
}

⸻

11.7 Snapshots

POST /api/snapshots
GET  /api/snapshots
GET  /api/snapshots/:id
POST /api/snapshots/:id/restore-preview

⸻

11.8 Importação da planilha

POST /api/imports/spreadsheet
GET  /api/imports/:id
POST /api/imports/:id/commit
POST /api/imports/:id/discard

Fluxo recomendado:

upload XLSX
→ parser identifica abas
→ gera preview
→ usuário revisa
→ cria snapshot before_import
→ importa para event_store
→ recalcula projeções

⸻

11.9 IA

POST /api/ai/chat
POST /api/ai/tools/simulate
GET  /api/ai/context
GET  /api/ai/interactions

Exemplo POST /api/ai/chat

{
  "message": "Posso fazer a viagem do Rio em junho?",
  "channel": "web",
  "mode": "advisor"
}

⸻

11.10 Bots

POST /webhooks/telegram
POST /webhooks/discord
POST /webhooks/whatsapp

⸻

12. Middlewares

12.1 Essenciais

Middleware	Função
request_id	Correlation ID
tracing	Logs estruturados
auth	Autenticação
workspace_context	Resolve workspace atual
idempotency_key	Evita duplicar lançamentos
rate_limit	Proteção da API
body_limit	Evita payload abusivo
error_mapper	Padroniza erros
audit_log	Registra comandos sensíveis

⸻

12.2 Middleware financeiro

ledger_invariant_guard

Valida:

débitos == créditos
amount > 0
currency compatível
contas ativas

past_immutability_guard

Bloqueia:

edição direta de transações realizadas
edição de lançamentos vencidos
deleção de entradas conciliadas

scenario_scope_guard

Garante que:

ação de cenário não vaze para ledger principal
shadow events fiquem isolados
merge seja explícito

⸻

13. Componentes do Sistema

13.1 Backend modules

api
application
domain
infrastructure
ai
bots
imports
projections

⸻

13.2 Componentes de domínio

Componente	Responsabilidade
LedgerService	Criar e validar lançamentos
CashflowEngine	Calcular fluxo diário/mensal
ScenarioEngine	Simular futuros alternativos
RuleEngine	Aplicar invariantes
TaxEngine	Automatizar DAS/INSS/pró-labore
SnapshotService	Criar checkpoints
RollbackService	Reverter eventos futuros
ProjectionBuilder	Atualizar read models
AdvisorContextBuilder	Montar contexto para IA

⸻

14. Estrutura de Pastas Rust

finance-os/
├── Cargo.toml
├── crates/
│   ├── api/
│   │   ├── src/
│   │   │   ├── main.rs
│   │   │   ├── router.rs
│   │   │   ├── state.rs
│   │   │   ├── error.rs
│   │   │   ├── middleware/
│   │   │   └── routes/
│   │   │       ├── accounts.rs
│   │   │       ├── transactions.rs
│   │   │       ├── ledger.rs
│   │   │       ├── cashflow.rs
│   │   │       ├── scenarios.rs
│   │   │       ├── snapshots.rs
│   │   │       ├── ai.rs
│   │   │       └── webhooks.rs
│   │
│   ├── domain/
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── money.rs
│   │   │   ├── account.rs
│   │   │   ├── transaction.rs
│   │   │   ├── ledger.rs
│   │   │   ├── scenario.rs
│   │   │   ├── snapshot.rs
│   │   │   ├── events.rs
│   │   │   ├── rules.rs
│   │   │   └── errors.rs
│   │
│   ├── application/
│   │   ├── src/
│   │   │   ├── commands/
│   │   │   ├── queries/
│   │   │   ├── services/
│   │   │   │   ├── ledger_service.rs
│   │   │   │   ├── cashflow_engine.rs
│   │   │   │   ├── scenario_engine.rs
│   │   │   │   ├── rollback_service.rs
│   │   │   │   └── tax_engine.rs
│   │   │   └── usecases/
│   │
│   ├── infrastructure/
│   │   ├── src/
│   │   │   ├── db/
│   │   │   │   ├── pool.rs
│   │   │   │   ├── migrations.rs
│   │   │   │   └── repositories/
│   │   │   ├── event_store/
│   │   │   ├── projections/
│   │   │   └── config.rs
│   │
│   ├── ai/
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── providers/
│   │   │   │   ├── openai.rs
│   │   │   │   ├── openrouter.rs
│   │   │   │   └── mock.rs
│   │   │   ├── tools/
│   │   │   ├── prompts/
│   │   │   ├── context_builder.rs
│   │   │   └── advisor.rs
│   │
│   ├── bots/
│   │   ├── src/
│   │   │   ├── telegram.rs
│   │   │   ├── discord.rs
│   │   │   └── whatsapp.rs
│   │
│   ├── importer/
│   │   ├── src/
│   │   │   ├── spreadsheet.rs
│   │   │   ├── mapper.rs
│   │   │   └── validation.rs
│   │
│   └── cli/
│       ├── src/
│       │   └── main.rs
│
├── migrations/
├── docs/
│   ├── product-spec.md
│   ├── business-rules.md
│   ├── ledger-model.md
│   ├── ai-advisor.md
│   └── api.md
└── docker-compose.yml

⸻

15. Decisões Técnicas e Justificativas

15.1 Monorepo com crates internas

Decisão

Usar workspace Rust com múltiplas crates.

Justificativa

Permite separar:

domínio puro
API
infraestrutura
IA
bots
importador
CLI

Sem criar microserviços cedo demais.

⸻

15.2 Modular monolith antes de microserviços

Decisão

Começar como monólito modular.

Justificativa

O produto é pessoal e de alto domínio. Separar serviços cedo aumentaria complexidade sem ganho real.

Evolução possível:

MVP modular monolith
→ separar workers de IA
→ separar bots
→ separar projeções pesadas

⸻

15.3 PostgreSQL como fonte persistente

Decisão

PostgreSQL para ledger, eventos, snapshots e projeções.

Justificativa

O domínio exige:

consistência
transações
consultas temporais
auditoria
relatórios

⸻

15.4 Event store próprio no MVP

Decisão

Criar tabela própria event_store.

Justificativa

Você precisa de regras específicas:

rollback só de futuro
shadow branches
bitemporalidade
eventos da IA
merge controlado
histórico comportamental

Frameworks são úteis, mas o modelo merece controle inicial.

⸻

15.5 Read models para fluxo diário e mensal

Decisão

Gerar tabelas de projeção.

Justificativa

Evita recalcular tudo a cada request e permite consultas rápidas para app, bots e IA.

⸻

15.6 IA com tool calling, não SQL livre

Decisão

A IA só interage via ferramentas autorizadas.

Justificativa

Evita:

alterações perigosas
interpretação errada de regra
SQL injection conceitual
decisões sem validação

⸻

15.7 Shadow scenario antes de merge

Decisão

Toda sugestão estrutural da IA cria cenário.

Justificativa

A IA pode sugerir, mas você aprova.

⸻

16. Decisões de Negócio e Justificativas

16.1 O produto não é “app de gastos”

Ele deve ser um sistema de decisão financeira pessoal.

Justificativa:

A planilha não está apenas registrando gastos. Ela está coordenando:

sobrevivência mensal
entrada PJ
hotel semanal
dívidas PF
JVeiga
ContaDev
transporte
lazer condicionado
reserva futura
patrimônio
Prodigen

⸻

16.2 O status financeiro é parte central do produto

Não basta ter pago ou não pago.

Você precisa de:

previsto
programado
planejado
estimado
recorrente
condicionado
a negociar
em aberto estratégico
realizado

Justificativa:

Sua gestão financeira real depende de intenção, risco, compromisso e flexibilidade.

⸻

16.3 A IA deve conhecer histórico de decisão

Não basta a IA ver saldo atual.

Ela deve saber:

o que mudou
por que mudou
quem mudou
o que foi descartado
o que foi recorrente
o que virou risco

Justificativa:

Isso permite insights comportamentais e estratégicos.

⸻

16.4 O app deve aceitar incerteza

A vida financeira não é binária.

Exemplo:

Viagem Rio: condicionada
Hotel semana 6-7: prevista
ContaDev anual: pendente
Dias perdidos hotel: a negociar

O sistema deve modelar isso formalmente.

⸻

17. MVP Recomendado

Fase 1 — Core financeiro

Entregar:

importação da planilha
plano de contas
transactions
ledger entries
fluxo diário
fluxo mensal
regra de ouro
status
prioridade

Não entregar ainda:

app bonito
WhatsApp
autonomia forte da IA
multiusuário complexo

⸻

Fase 2 — Event sourcing e snapshots

Entregar:

event_store
snapshots
histórico de mudanças
rollback de futuro
imutabilidade do passado

⸻

Fase 3 — IA consultiva

Entregar:

chat com contexto
get_cashflow
simulate_scenario
explain_risk
suggest_plan

A IA ainda não faz merge automático.

⸻

Fase 4 — Shadow planning

Entregar:

cenários
branches
merge
discard
rollback
diff entre cenários

⸻

Fase 5 — Bots pessoais

Entregar:

Telegram primeiro
WhatsApp depois
Discord opcional

⸻

18. Critérios de Pronto

Financeiro

Toda transação double-entry fecha em zero.
Nenhum lançamento realizado pode ser editado.
Toda correção passada gera estorno.
Fluxo diário bate com fluxo mensal.
Cenários não contaminam o fluxo principal.
Rollback só afeta futuro.

IA

Toda ação da IA é auditável.
Toda sugestão tem motivo.
Toda alteração estrutural cria cenário.
Nenhuma ferramenta perigosa roda sem validação.
Toda resposta mostra impacto financeiro.

Produto

Usuário consegue importar a planilha.
Usuário vê saldo diário e mensal.
Usuário simula compra/evento.
Usuário aprova ou descarta cenário.
Usuário pergunta ao consultor financeiro.
Usuário entende por que algo é risco.

⸻

19. Primeira implementação ideal

Eu começaria por este recorte:

1. Criar schema PostgreSQL.
2. Criar domínio Money, Account, Transaction, LedgerEntry.
3. Importar aba Lancamentos.
4. Mapear status da aba Como_Ler.
5. Gerar fluxo diário igual à aba Fluxo_Diario.
6. Gerar fluxo mensal igual à aba Fluxo_Mensal.
7. Criar endpoint /api/ai/context.
8. Criar endpoint /api/scenarios/simulate.
9. Criar CLI para testar:
   finance-os import planilha.xlsx
   finance-os cashflow daily
   finance-os simulate expense --amount 4000 --date 2026-08-10

Esse caminho valida o coração do produto antes de interface, bots e autonomia da IA.

⸻

20. Síntese Arquitetural

A arquitetura ideal é:

Rust + Axum + Tokio
PostgreSQL + SQLx
Ledger double-entry
Event store próprio
Snapshots imutáveis
Read models de fluxo diário/mensal
IA com OpenAI/OpenRouter via tool calling
Shadow scenarios antes de merge
Bots como canais, não como core
Tauri/Web depois do domínio estabilizado

O ponto mais importante: não transformar a planilha em CRUD.

O produto certo é um motor financeiro pessoal bitemporal, com contabilidade real, planejamento estratégico, rastreabilidade e IA operando sobre ferramentas seguras.
