from flask import Blueprint, render_template, redirect, url_for, request, flash
from flask_login import login_user, logout_user, login_required, current_user
from werkzeug.security import check_password_hash, generate_password_hash
from app.models import User, db
from app.decorators import admin_required
from app.auth.forms import SetUserPasswordForm

auth_bp = Blueprint('auth', __name__)


@auth_bp.route('/login')
def login():
    return render_template('login.html')


@auth_bp.route('/login', methods=['POST'])
def login_post():
    username = request.form.get('username')
    password = request.form.get('password')
    remember = True if request.form.get('remember') else False

    user = User.query.filter_by(username=username).first()

    if not user or not check_password_hash(user.password, password):
        flash('Please check your login details and try again.', 'error')
        return redirect(url_for('auth.login'))

    login_user(user, remember=remember)
    return redirect(url_for('main.profile'))


@auth_bp.route('/logout')
@login_required
def logout():
    logout_user()
    return redirect(url_for('auth.login'))


@auth_bp.route('/signup')
def signup():
    return render_template('signup.html')


@auth_bp.route('/signup', methods=['POST'])
def signup_post():
    username = request.form.get('username')
    password = request.form.get('password')

    user = User.query.filter_by(username=username).first()

    if user:
        flash('Username already exists', 'error')
        return redirect(url_for('auth.signup'))

    if User.query.count() == 0:
        new_user = User(username=username, password=generate_password_hash(
            password, method='pbkdf2:sha256'), roles='admin')
    else:
        new_user = User(username=username, password=generate_password_hash(
            password, method='pbkdf2:sha256'))

    db.session.add(new_user)
    db.session.commit()

    return redirect(url_for('admin.dashboard'))

@auth_bp.route('/change_password')
@login_required
def change_password():
    return render_template('profile/change_password.html')

@auth_bp.route('/change_password', methods=['POST'])
@login_required
def change_password_post():
    old_password = request.form.get('old_password')
    new_password = request.form.get('new_password')

    if not check_password_hash(current_user.password, old_password):
        flash('Old password is incorrect', 'error')
        return redirect(url_for('auth.change_password'))

    current_user.password = generate_password_hash(
        new_password, method='pbkdf2:sha256')
    db.session.commit()

    return redirect(url_for('main.profile'))


@auth_bp.route('/set_user_password', methods=['GET', 'POST'])
@admin_required
def set_user_password():
    form = SetUserPasswordForm()
    form.username.choices = [(user.username, user.username)
                             for user in User.query.all()]

    if form.validate_on_submit():
        username = form.username.data
        new_password = form.password.data
        user = User.query.filter_by(username=username).first()

        # check if user is not admin
        if user.has_role('admin'):
            flash('Nelze změnit heslo administrátora.', 'error')
            return redirect(url_for('admin.dashboard'))

        if user:
            user.password = generate_password_hash(
                new_password, method='pbkdf2:sha256')
            db.session.commit()
            flash('Heslo bylo úspěšně nastaveno.', 'success')
        else:
            flash('Uživatel s tímto uživatelským jménem neexistuje.', 'error')
        return redirect(url_for('admin.dashboard'))
    return render_template('admin/pass_reset.html', form=form)
