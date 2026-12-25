-- Kumo profiles and friendships migration
-- Safe to re-run: tables, policies, grants and functions are all idempotent.

create table if not exists public.profiles (
    id uuid references auth.users on delete cascade primary key,
    username text unique not null,
    minecraft_username text,
    avatar_url text,
    created_at timestamp with time zone default timezone('utc'::text, now()) not null
);

alter table public.profiles enable row level security;

drop policy if exists "Public profiles are viewable by everyone." on public.profiles;
create policy "Public profiles are viewable by everyone." on public.profiles
    for select using (true);

drop policy if exists "Users can insert their own profile." on public.profiles;
create policy "Users can insert their own profile." on public.profiles
    for insert with check (auth.uid() = id);

drop policy if exists "Users can update own profile." on public.profiles;
create policy "Users can update own profile." on public.profiles
    for update using (auth.uid() = id);

create table if not exists public.friendships (
    id uuid default gen_random_uuid() primary key,
    user_id uuid references public.profiles(id) on delete cascade not null,
    friend_id uuid references public.profiles(id) on delete cascade not null,
    status text default 'pending' not null,
    created_at timestamp with time zone default timezone('utc'::text, now()) not null,
    constraint unique_friendship unique (user_id, friend_id)
);

create index if not exists friendships_friend_id_idx on public.friendships (friend_id);

alter table public.friendships enable row level security;

drop policy if exists "Users can view their own friendships." on public.friendships;
create policy "Users can view their own friendships." on public.friendships
    for select using (auth.uid() = user_id or auth.uid() = friend_id);

drop policy if exists "Users can insert friendships." on public.friendships;
create policy "Users can insert friendships." on public.friendships
    for insert with check (auth.uid() = user_id);

drop policy if exists "Users can update their own friendships." on public.friendships;
create policy "Users can update their own friendships." on public.friendships
    for update using (auth.uid() = user_id or auth.uid() = friend_id);

drop policy if exists "Users can delete their own friendships." on public.friendships;
create policy "Users can delete their own friendships." on public.friendships
    for delete using (auth.uid() = user_id or auth.uid() = friend_id);

grant usage on schema public to anon, authenticated;
grant select on public.profiles to anon, authenticated;
grant insert, update on public.profiles to authenticated;
grant select, insert, update, delete on public.friendships to authenticated;

-- Helper RPC functions
create or replace function public.kumo_nickname_taken(p_nickname text)
returns boolean
language sql
security definer
set search_path = public
as $$
    select exists (
        select 1 from public.profiles where username = p_nickname or minecraft_username = p_nickname
    );
$$;

create or replace function public.kumo_resolve_login(p_identifier text, p_password text)
returns text
language plpgsql
security definer
set search_path = public
as $$
declare
    v_email text;
begin
    if p_identifier like '%@%' then
        return p_identifier;
    end if;
    select u.email into v_email
    from auth.users u
    join public.profiles p on p.id = u.id
    where p.username = p_identifier or p.minecraft_username = p_identifier;
    return v_email;
end;
$$;

grant execute on function public.kumo_nickname_taken(text) to anon, authenticated;
grant execute on function public.kumo_resolve_login(text, text) to anon, authenticated;

notify pgrst, 'reload schema';
