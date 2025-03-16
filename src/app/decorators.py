from functools import wraps
from flask import redirect, url_for, flash
from flask_login import current_user


def admin_required(f):
    @wraps(f)
    def decorated_function(*args, **kwargs):
        if not current_user.is_authenticated:
            flash('Prosím, přihlašte se.', 'warn')
            return redirect(url_for('auth.login'))
        if not current_user.has_role('admin'):
            flash('Nemáte přístup k těmto stránkám.', 'warn')
            return redirect(url_for('main.home'))
        return f(*args, **kwargs)
    return decorated_function

def control_required(f):
    @wraps(f)
    def decorated_function(*args, **kwargs):
        if not current_user.is_authenticated:
            flash('Prosím, přihlašte se.', 'warn')
        if not (current_user.has_role('controlor') or current_user.has_role('admin')):
            flash('Nemáte přístup k těmto stránkám.', 'warn')
            return redirect(url_for('main.home'))
        return f(*args, **kwargs)
    return decorated_function